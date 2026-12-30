//! Pure-Rust document scan image processing pipeline:
//! validation, automatic paper boundary detection, perspective warp,
//! local illumination normalization (shadow removal), enhancement filters, cropping, and encoding.

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, GrayImage, ImageBuffer, ImageFormat, Luma, Rgb, RgbImage};
use imageproc::contours::find_contours_with_threshold;
use imageproc::contrast::otsu_level;
use imageproc::geometric_transformations::{warp_into, Interpolation, Projection};
use imageproc::geometry::{approximate_polygon_dp, arc_length, contour_area, convex_hull};
use imageproc::gradients::sobel_gradient_map;
use imageproc::point::Point;

use crate::models::{
    AppError, AppResult, FilterPreset, NormalizedPoint, QuadPoints, SelectionRect,
    SupportedImageFormat,
};

/// Contract for image loading, paper boundary detection, perspective warp, enhancement, and encoding.
pub trait ImageProcessor: Send + Sync {
    /// Reads and validates an image file from disk, returning normalized PNG bytes.
    fn load_validated_image(&self, path: &Path) -> AppResult<Vec<u8>>;

    /// Detects the 4-corner paper boundary (`QuadPoints` in `[0.0, 1.0]`), falling back to full frame if none isolated.
    fn detect_document_quad(&self, image_bytes: &[u8]) -> AppResult<QuadPoints>;

    /// Rectifies a document quad via projective perspective warp, preserving physical page proportions.
    fn perspective_warp_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>>;

    /// Crops a rectangular region from encoded image bytes and returns PNG bytes.
    fn crop_rect(&self, image_bytes: &[u8], rect: &SelectionRect) -> AppResult<Vec<u8>>;

    /// Crops using normalized `[0.0, 1.0]` bounding corners and returns PNG bytes.
    fn crop_normalized_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>>;

    /// Applies perspective crop (`quad`), rotation (`0/90/180/270`), and a document scan filter preset.
    fn enhance_page_with_quad(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        quad: &QuadPoints,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>>;

    /// Applies rotation (`0/90/180/270`) and a document scan filter preset on the full image.
    fn enhance_page(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>>;

    /// Scales an image down preserving aspect ratio for workspace card thumbnails.
    fn make_thumbnail_png(&self, image_bytes: &[u8], max_edge: u32) -> AppResult<Vec<u8>>;

    /// Encodes an image cleanly as compressed JPEG bytes (`1..=100` quality) matching dimensions.
    fn encode_jpeg(&self, image_bytes: &[u8], quality: u8) -> AppResult<Vec<u8>>;

    /// Encodes image bytes to base64 string without `data:image/...` prefix.
    fn encode_base64(&self, image_bytes: &[u8]) -> String;

    /// Encodes PNG bytes into a `data:image/png;base64,...` URL for UI preview.
    fn to_png_data_url(&self, png_bytes: &[u8]) -> String;
}

/// Pure-Rust implementation backed by `image` and `imageproc`.
#[derive(Debug, Default)]
pub struct PureRustImageProcessor;

#[derive(Debug, Clone, Copy)]
struct QuadCandidate {
    corners: [(f32, f32); 4],
    score: f32,
}

impl PureRustImageProcessor {
    /// Encodes a `DynamicImage` into PNG bytes cleanly.
    pub fn encode_png(img: &DynamicImage) -> AppResult<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        img.write_to(&mut cursor, ImageFormat::Png)?;
        Ok(cursor.into_inner())
    }

    /// Creates a clean synthetic sample scan page PNG (useful for tests & demo scan).
    pub fn generate_sample_scan_png(width: u32, height: u32) -> AppResult<Vec<u8>> {
        let mut buf = RgbImage::from_pixel(width, height, Rgb([248, 250, 252]));
        for y in 20..52.min(height) {
            for x in 24..width.saturating_sub(24) {
                buf.put_pixel(x, y, Rgb([25, 188, 170]));
            }
        }
        for line_idx in 0..6 {
            let y0 = 78 + line_idx * 28;
            if y0 + 10 >= height {
                break;
            }
            let line_w = width.saturating_sub(48 + (line_idx % 3) * 40);
            for y in y0..y0 + 8 {
                for x in 24..24 + line_w {
                    buf.put_pixel(x, y, Rgb([52, 58, 64]));
                }
            }
        }
        Self::encode_png(&DynamicImage::ImageRgb8(buf))
    }

    /// Checks whether a `QuadPoints` covers essentially the full image `(0,0)..(1,1)`.
    pub fn is_full_frame_quad(quad: &QuadPoints) -> bool {
        let eps = 0.008_f32;
        (quad.top_left.x - 0.0).abs() <= eps
            && (quad.top_left.y - 0.0).abs() <= eps
            && (quad.top_right.x - 1.0).abs() <= eps
            && (quad.top_right.y - 0.0).abs() <= eps
            && (quad.bottom_right.x - 1.0).abs() <= eps
            && (quad.bottom_right.y - 1.0).abs() <= eps
            && (quad.bottom_left.x - 0.0).abs() <= eps
            && (quad.bottom_left.y - 1.0).abs() <= eps
    }

    fn apply_rotation(img: DynamicImage, rotation_deg: u16) -> DynamicImage {
        match rotation_deg % 360 {
            90 => img.rotate90(),
            180 => img.rotate180(),
            270 => img.rotate270(),
            _ => img,
        }
    }

    /// Separable O(N) sliding window extremum (`find_max = true` for max, `false` for min).
    fn sliding_extremum_1d(src: &[u8], len: usize, radius: usize, find_max: bool) -> Vec<u8> {
        if len == 0 || radius == 0 {
            return src.to_vec();
        }
        let mut out = vec![0u8; len];
        let mut dq: VecDeque<(usize, u8)> = VecDeque::with_capacity(radius * 2 + 2);
        let right_init = radius.min(len.saturating_sub(1));
        for (i, &val) in src.iter().enumerate().take(right_init + 1) {
            while let Some(&(_, back_v)) = dq.back() {
                if (find_max && back_v <= val) || (!find_max && back_v >= val) {
                    dq.pop_back();
                } else {
                    break;
                }
            }
            dq.push_back((i, val));
        }

        for (center, slot) in out.iter_mut().enumerate().take(len) {
            let add_idx = center + radius;
            if add_idx < len && add_idx > right_init {
                let val = src[add_idx];
                while let Some(&(_, back_v)) = dq.back() {
                    if (find_max && back_v <= val) || (!find_max && back_v >= val) {
                        dq.pop_back();
                    } else {
                        break;
                    }
                }
                dq.push_back((add_idx, val));
            }
            let min_keep = center.saturating_sub(radius);
            while let Some(&(front_idx, _)) = dq.front() {
                if front_idx < min_keep {
                    dq.pop_front();
                } else {
                    break;
                }
            }
            *slot = dq.front().map(|&(_, v)| v).unwrap_or(src[center]);
        }
        out
    }

    fn morph_filter_plane(plane: &[u8], w: usize, h: usize, radius: usize, find_max: bool) -> Vec<u8> {
        if w == 0 || h == 0 || radius == 0 {
            return plane.to_vec();
        }
        let mut horiz = vec![0u8; w * h];
        for y in 0..h {
            let row = &plane[y * w..(y + 1) * w];
            let filtered = Self::sliding_extremum_1d(row, w, radius, find_max);
            horiz[y * w..(y + 1) * w].copy_from_slice(&filtered);
        }

        let mut out = vec![0u8; w * h];
        let mut col_buf = vec![0u8; h];
        for x in 0..w {
            for y in 0..h {
                col_buf[y] = horiz[y * w + x];
            }
            let filtered = Self::sliding_extremum_1d(&col_buf, h, radius, find_max);
            for y in 0..h {
                out[y * w + x] = filtered[y];
            }
        }
        out
    }

    fn morph_close_gray(gray: &GrayImage, radius: usize) -> GrayImage {
        let (w_u, h_u) = gray.dimensions();
        let w = w_u as usize;
        let h = h_u as usize;
        if radius == 0 || w == 0 || h == 0 {
            return gray.clone();
        }
        // Pad with dark borders so outer desk margins are never dilated permanently to the image edge.
        let pw = w + radius * 2;
        let ph = h + radius * 2;
        let mut padded = vec![0u8; pw * ph];
        let raw = gray.as_raw();
        for y in 0..h {
            let dst_off = (y + radius) * pw + radius;
            let src_off = y * w;
            padded[dst_off..dst_off + w].copy_from_slice(&raw[src_off..src_off + w]);
        }
        let dilated = Self::morph_filter_plane(&padded, pw, ph, radius, true);
        let closed_padded = Self::morph_filter_plane(&dilated, pw, ph, radius, false);
        let mut unpadded = vec![0u8; w * h];
        for y in 0..h {
            let src_off = (y + radius) * pw + radius;
            let dst_off = y * w;
            unpadded[dst_off..dst_off + w].copy_from_slice(&closed_padded[src_off..src_off + w]);
        }
        ImageBuffer::from_raw(w_u, h_u, unpadded).unwrap_or_else(|| gray.clone())
    }

    fn box_blur_plane(plane: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
        if w == 0 || h == 0 || radius == 0 {
            return plane.to_vec();
        }
        let mut horiz = vec![0u8; w * h];
        let mut row_prefix = vec![0u32; w + 1];
        for y in 0..h {
            row_prefix[0] = 0;
            let row = &plane[y * w..(y + 1) * w];
            for x in 0..w {
                row_prefix[x + 1] = row_prefix[x] + u32::from(row[x]);
            }
            for x in 0..w {
                let lo = x.saturating_sub(radius);
                let hi = (x + radius + 1).min(w);
                let count = (hi - lo).max(1) as u32;
                horiz[y * w + x] = ((row_prefix[hi] - row_prefix[lo]) / count) as u8;
            }
        }

        let mut out = vec![0u8; w * h];
        let mut col_prefix = vec![0u32; h + 1];
        for x in 0..w {
            col_prefix[0] = 0;
            for y in 0..h {
                col_prefix[y + 1] = col_prefix[y] + u32::from(horiz[y * w + x]);
            }
            for y in 0..h {
                let lo = y.saturating_sub(radius);
                let hi = (y + radius + 1).min(h);
                let count = (hi - lo).max(1) as u32;
                out[y * w + x] = ((col_prefix[hi] - col_prefix[lo]) / count) as u8;
            }
        }
        out
    }

    /// Computes smooth local paper background `(bg_r, bg_g, bg_b)` in `O(W*H)` via block-max proxy + morph max + double box blur.
    fn estimate_local_paper_background(rgb: &RgbImage) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let (w_u, h_u) = rgb.dimensions();
        let w = w_u as usize;
        let h = h_u as usize;

        let max_dim = w.max(h);
        let max_work = 960_usize;
        let block = if max_dim > max_work {
            max_dim.div_ceil(max_work)
        } else {
            1
        };
        let pw = (w / block).max(16).min(w.max(1));
        let ph = (h / block).max(16).min(h.max(1));

        let mut pr = vec![0u8; pw * ph];
        let mut pg = vec![0u8; pw * ph];
        let mut pb = vec![0u8; pw * ph];
        let raw = rgb.as_raw();

        for py in 0..ph {
            let y0 = (py * h) / ph;
            let y1 = (((py + 1) * h) / ph).max(y0 + 1).min(h);
            for px in 0..pw {
                let x0 = (px * w) / pw;
                let x1 = (((px + 1) * w) / pw).max(x0 + 1).min(w);
                let mut mr = 0u8;
                let mut mg = 0u8;
                let mut mb = 0u8;
                for sy in y0..y1 {
                    let row_off = sy * w * 3;
                    for sx in x0..x1 {
                        let idx = row_off + sx * 3;
                        mr = mr.max(raw[idx]);
                        mg = mg.max(raw[idx + 1]);
                        mb = mb.max(raw[idx + 2]);
                    }
                }
                let p_idx = py * pw + px;
                pr[p_idx] = mr;
                pg[p_idx] = mg;
                pb[p_idx] = mb;
            }
        }

        // Tight morphological closing (dilate -> erode) erases ink strokes cleanly while tracking
        // curved page shadow ramps accurately without uphill smearing.
        let r_morph = ((pw.min(ph) as f32) * 0.015).round().clamp(5.0, 12.0) as usize;
        let r_blur = 2_usize;

        let smooth_channel = |plane: Vec<u8>| -> Vec<u8> {
            let max_p = Self::morph_filter_plane(&plane, pw, ph, r_morph, true);
            let closed_p = Self::morph_filter_plane(&max_p, pw, ph, r_morph, false);
            Self::box_blur_plane(&closed_p, pw, ph, r_blur)
        };

        let br_p = smooth_channel(pr);
        let bg_p = smooth_channel(pg);
        let bb_p = smooth_channel(pb);

        let mut out_r = vec![255.0_f32; w * h];
        let mut out_g = vec![255.0_f32; w * h];
        let mut out_b = vec![255.0_f32; w * h];

        for y in 0..h {
            let fy = if h > 1 {
                (y as f32) * ((ph - 1) as f32) / ((h - 1) as f32)
            } else {
                0.0
            };
            let y0 = (fy.floor() as usize).min(ph - 1);
            let y1 = (y0 + 1).min(ph - 1);
            let wy = fy - (y0 as f32);

            for x in 0..w {
                let fx = if w > 1 {
                    (x as f32) * ((pw - 1) as f32) / ((w - 1) as f32)
                } else {
                    0.0
                };
                let x0 = (fx.floor() as usize).min(pw - 1);
                let x1 = (x0 + 1).min(pw - 1);
                let wx = fx - (x0 as f32);

                let i00 = y0 * pw + x0;
                let i10 = y0 * pw + x1;
                let i01 = y1 * pw + x0;
                let i11 = y1 * pw + x1;

                let sample = |arr: &[u8]| -> f32 {
                    let top = f32::from(arr[i00]) * (1.0 - wx) + f32::from(arr[i10]) * wx;
                    let bot = f32::from(arr[i01]) * (1.0 - wx) + f32::from(arr[i11]) * wx;
                    top * (1.0 - wy) + bot * wy
                };

                let dst_idx = y * w + x;
                out_r[dst_idx] = sample(&br_p);
                out_g[dst_idx] = sample(&bg_p);
                out_b[dst_idx] = sample(&bb_p);
            }
        }

        (out_r, out_g, out_b)
    }

    fn apply_filter(img: DynamicImage, filter: FilterPreset) -> DynamicImage {
        if filter == FilterPreset::Original {
            return img;
        }

        let rgb = img.to_rgb8();
        let (w_u, h_u) = rgb.dimensions();
        let w = w_u as usize;
        let h = h_u as usize;
        let (bg_r, bg_g, bg_b) = Self::estimate_local_paper_background(&rgb);
        let src = rgb.as_raw();
        let total = w * h;

        let mut div_rgb = vec![0.0_f32; total * 3];
        let mut y_div_map = vec![0.0_f32; total];

        for i in 0..total {
            let idx = i * 3;
            let sr = f32::from(src[idx]);
            let sg = f32::from(src[idx + 1]);
            let sb = f32::from(src[idx + 2]);

            // Illumination division: lower floor to 24.0 so curled/shaded paper margins brighten to white cleanly.
            let dr = ((sr * 255.0) / bg_r[i].max(24.0)).clamp(0.0, 255.0);
            let dg = ((sg * 255.0) / bg_g[i].max(24.0)).clamp(0.0, 255.0);
            let db = ((sb * 255.0) / bg_b[i].max(24.0)).clamp(0.0, 255.0);
            div_rgb[idx] = dr;
            div_rgb[idx + 1] = dg;
            div_rgb[idx + 2] = db;
            y_div_map[i] = 0.299 * dr + 0.587 * dg + 0.114 * db;
        }

        // 3x3 Gaussian-weighted local mean for crisp high-pass stroke & ruled-line sharpening.
        let mut y_blur_map = vec![0.0_f32; total];
        for y in 0..h {
            let ym1 = y.saturating_sub(1);
            let yp1 = (y + 1).min(h - 1);
            for x in 0..w {
                let xm1 = x.saturating_sub(1);
                let xp1 = (x + 1).min(w - 1);
                let sum = y_div_map[ym1 * w + xm1]
                    + 2.0 * y_div_map[ym1 * w + x]
                    + y_div_map[ym1 * w + xp1]
                    + 2.0 * y_div_map[y * w + xm1]
                    + 4.0 * y_div_map[y * w + x]
                    + 2.0 * y_div_map[y * w + xp1]
                    + y_div_map[yp1 * w + xm1]
                    + 2.0 * y_div_map[yp1 * w + x]
                    + y_div_map[yp1 * w + xp1];
                y_blur_map[y * w + x] = sum / 16.0;
            }
        }

        let mut out = vec![0u8; total * 3];

        for i in 0..total {
            let idx = i * 3;
            let sr = f32::from(src[idx]);
            let sg = f32::from(src[idx + 1]);
            let sb = f32::from(src[idx + 2]);
            let dr = div_rgb[idx];
            let dg = div_rgb[idx + 1];
            let db = div_rgb[idx + 2];
            let y_div = y_div_map[i];
            let y_blur = y_blur_map[i];
            let bg_luma = 0.299 * bg_r[i] + 0.587 * bg_g[i] + 0.114 * bg_b[i];
            // Attenuate sharpening inside very dark shadowed edges so JPEG grain doesn't turn speckled.
            let sharp_gain = 1.05 * ((bg_luma - 32.0) / 110.0).clamp(0.25, 1.0);
            let y_sharp = (y_div + sharp_gain * (y_div - y_blur)).clamp(0.0, 255.0);

            match filter {
                FilterPreset::Original => {}
                FilterPreset::Grayscale => {
                    let g = (((y_sharp - 26.0) / (232.0 - 26.0))
                        .clamp(0.0, 1.0)
                        .powf(1.35)
                        * 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    out[idx] = g;
                    out[idx + 1] = g;
                    out[idx + 2] = g;
                }
                FilterPreset::BlackAndWhite => {
                    // High-detail CamScanner B&W parity: spotless #FFFFFF paper + deep black text & crisp ruled lines.
                    let bw = if y_div >= 208.0 && y_blur >= 206.0 {
                        255
                    } else {
                        let norm = ((y_sharp - 50.0) / (212.0 - 50.0)).clamp(0.0, 1.0);
                        (norm.powf(2.95) * 255.0).round().clamp(0.0, 255.0) as u8
                    };
                    out[idx] = bw;
                    out[idx + 1] = bw;
                    out[idx + 2] = bw;
                }
                FilterPreset::AutoEnhance => {
                    // Balanced shadow-free enhancement preserving color & crisp ink contrast.
                    let target_y = if y_div >= 216.0 && y_blur >= 214.0 {
                        255.0
                    } else {
                        ((y_sharp - 28.0) / (218.0 - 28.0)).clamp(0.0, 1.0).powf(1.85) * 255.0
                    };
                    let delta = target_y - y_div;
                    out[idx] = ((dr * 0.88 + sr * 0.12) + delta * 0.88).round().clamp(0.0, 255.0) as u8;
                    out[idx + 1] = ((dg * 0.88 + sg * 0.12) + delta * 0.88).round().clamp(0.0, 255.0) as u8;
                    out[idx + 2] = ((db * 0.88 + sb * 0.12) + delta * 0.88).round().clamp(0.0, 255.0) as u8;
                }
                FilterPreset::MagicColor => {
                    // Signature CamScanner-style scan: pure #FFFFFF paper + razor-sharp deep ink (colored ink preserved).
                    if y_div >= 208.0 && y_blur >= 205.0 {
                        out[idx] = 255;
                        out[idx + 1] = 255;
                        out[idx + 2] = 255;
                    } else {
                        let norm = ((y_sharp - 44.0) / (212.0 - 44.0)).clamp(0.0, 1.0);
                        let mapped = norm.powf(2.65);
                        let target_y = mapped * 255.0;
                        let sat = 1.35 * (1.0 - mapped).clamp(0.0, 1.0);
                        let rr = (target_y + (dr - y_div) * sat).round().clamp(0.0, 255.0) as u8;
                        let gg = (target_y + (dg - y_div) * sat).round().clamp(0.0, 255.0) as u8;
                        let bb = (target_y + (db - y_div) * sat).round().clamp(0.0, 255.0) as u8;
                        out[idx] = rr;
                        out[idx + 1] = gg;
                        out[idx + 2] = bb;
                    }
                }
            }
        }

        let buf = RgbImage::from_raw(w_u, h_u, out).unwrap_or(rgb);
        DynamicImage::ImageRgb8(buf)
    }

    fn intersect_lines(
        a1: (f32, f32),
        a2: (f32, f32),
        b1: (f32, f32),
        b2: (f32, f32),
    ) -> Option<(f32, f32)> {
        let dax = a2.0 - a1.0;
        let day = a2.1 - a1.1;
        let dbx = b2.0 - b1.0;
        let dby = b2.1 - b1.1;
        let denom = dax * dby - day * dbx;
        if denom.abs() < 1e-4 {
            return None;
        }
        let c1 = a1.0 * a2.1 - a1.1 * a2.0;
        let c2 = b1.0 * b2.1 - b1.1 * b2.0;
        let px = (c1 * dbx - dax * c2) / denom;
        let py = (c1 * dby - day * c2) / denom;
        if px.is_finite() && py.is_finite() {
            Some((px, py))
        } else {
            None
        }
    }

    fn fit_quad_from_convex_poly(poly: &[Point<i32>], pw: u32, ph: u32) -> Option<[(f32, f32); 4]> {
        if poly.len() < 4 {
            return None;
        }
        if poly.len() == 4 {
            let mut pts = [(0.0_f32, 0.0_f32); 4];
            for (slot, p) in pts.iter_mut().zip(poly.iter()) {
                *slot = (p.x as f32, p.y as f32);
            }
            return Some(pts);
        }

        // Recover sharp quad corners on slightly rounded notebooks by intersecting the 4 longest polygon sides.
        let n = poly.len();
        let mut edges: Vec<(usize, f32)> = (0..n)
            .map(|i| {
                let p0 = poly[i];
                let p1 = poly[(i + 1) % n];
                let dx = (p1.x - p0.x) as f32;
                let dy = (p1.y - p0.y) as f32;
                (i, (dx * dx + dy * dy).sqrt())
            })
            .collect();
        edges.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut top4: Vec<usize> = edges.into_iter().take(4).map(|(idx, _)| idx).collect();
        top4.sort_unstable();

        let margin_x = (pw as f32) * 0.08;
        let margin_y = (ph as f32) * 0.08;
        let mut corners = [(0.0_f32, 0.0_f32); 4];
        for (slot_idx, corner) in corners.iter_mut().enumerate() {
            let e_cur = top4[slot_idx];
            let e_next = top4[(slot_idx + 1) % 4];
            let a1 = (poly[e_cur].x as f32, poly[e_cur].y as f32);
            let a2 = (poly[(e_cur + 1) % n].x as f32, poly[(e_cur + 1) % n].y as f32);
            let b1 = (poly[e_next].x as f32, poly[e_next].y as f32);
            let b2 = (poly[(e_next + 1) % n].x as f32, poly[(e_next + 1) % n].y as f32);
            let pt = Self::intersect_lines(a1, a2, b1, b2)?;
            if pt.0 < -margin_x
                || pt.0 > (pw as f32) + margin_x
                || pt.1 < -margin_y
                || pt.1 > (ph as f32) + margin_y
            {
                return None;
            }
            *corner = (
                pt.0.clamp(0.0, (pw.saturating_sub(1)) as f32),
                pt.1.clamp(0.0, (ph.saturating_sub(1)) as f32),
            );
        }
        Some(corners)
    }

    fn order_quad_corners(mut pts: [(f32, f32); 4]) -> [(f32, f32); 4] {
        let cx = (pts[0].0 + pts[1].0 + pts[2].0 + pts[3].0) * 0.25;
        let cy = (pts[0].1 + pts[1].1 + pts[2].1 + pts[3].1) * 0.25;
        pts.sort_by(|a, b| {
            let aa = (a.1 - cy).atan2(a.0 - cx);
            let bb = (b.1 - cy).atan2(b.0 - cx);
            aa.total_cmp(&bb)
        });
        // atan2 in [-PI, PI]: rotate cyclic array so top-left (smallest x + y) is index 0: [TL, TR, BR, BL].
        let mut min_idx = 0usize;
        let mut min_sum = f32::MAX;
        for (i, &(x, y)) in pts.iter().enumerate() {
            if x + y < min_sum {
                min_sum = x + y;
                min_idx = i;
            }
        }
        [
            pts[min_idx],
            pts[(min_idx + 1) % 4],
            pts[(min_idx + 2) % 4],
            pts[(min_idx + 3) % 4],
        ]
    }

    fn quad_area(pts: &[(f32, f32); 4]) -> f32 {
        let mut acc = 0.0_f32;
        for i in 0..4 {
            let j = (i + 1) % 4;
            acc += pts[i].0 * pts[j].1 - pts[j].0 * pts[i].1;
        }
        acc.abs() * 0.5
    }

    fn point_in_quad(x: f32, y: f32, q: &[(f32, f32); 4]) -> bool {
        let mut pos = false;
        let mut neg = false;
        for i in 0..4 {
            let (ax, ay) = q[i];
            let (bx, by) = q[(i + 1) % 4];
            let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
            if cross > 0.0 {
                pos = true;
            } else if cross < 0.0 {
                neg = true;
            }
        }
        !(pos && neg)
    }

    fn evaluate_quad_candidate(
        mut corners: [(f32, f32); 4],
        closed_luma: &GrayImage,
        sobel: &image::ImageBuffer<Luma<u16>, Vec<u16>>,
        pw: u32,
        ph: u32,
    ) -> Option<QuadCandidate> {
        let max_x = pw.saturating_sub(1) as f32;
        let max_y = ph.saturating_sub(1) as f32;
        for p in &mut corners {
            if p.0 <= 1.5 {
                p.0 = 0.0;
            } else if p.0 >= max_x - 1.5 {
                p.0 = max_x;
            }
            if p.1 <= 1.5 {
                p.1 = 0.0;
            } else if p.1 >= max_y - 1.5 {
                p.1 = max_y;
            }
        }

        let ordered = Self::order_quad_corners(corners);
        let img_area = (pw as f32) * (ph as f32);
        let area = Self::quad_area(&ordered);
        let area_ratio = area / img_area.max(1.0);
        if !(0.20..=0.95).contains(&area_ratio) {
            return None;
        }

        let min_dim = (pw.min(ph)) as f32;
        for i in 0..4 {
            let a = ordered[i];
            let b = ordered[(i + 1) % 4];
            let edge_len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            if edge_len < min_dim * 0.22 {
                return None;
            }
        }

        // Verify inside-paper is brighter than outside desk and measure edge Sobel alignment.
        let mut inside_sum = 0.0_f64;
        let mut inside_n = 0u64;
        let mut outside_sum = 0.0_f64;
        let mut outside_n = 0u64;
        let step = 4u32;
        for y in (0..ph).step_by(step as usize) {
            for x in (0..pw).step_by(step as usize) {
                let v = f64::from(closed_luma.get_pixel(x, y).0[0]);
                if Self::point_in_quad(x as f32, y as f32, &ordered) {
                    inside_sum += v;
                    inside_n += 1;
                } else {
                    outside_sum += v;
                    outside_n += 1;
                }
            }
        }
        if inside_n == 0 || outside_n == 0 {
            return None;
        }
        let inside_mean = (inside_sum / inside_n as f64) as f32;
        let outside_mean = (outside_sum / outside_n as f64) as f32;
        let contrast = inside_mean - outside_mean;
        if contrast < 14.0 {
            return None;
        }

        // Measure Sobel gradient along the 4 edges (ignores smooth shadow edges mid-paper!).
        let mut edge_grad_sum = 0.0_f32;
        let mut edge_samples = 0u32;
        for i in 0..4 {
            let (ax, ay) = ordered[i];
            let (bx, by) = ordered[(i + 1) % 4];
            // Skip frame-boundary clamped segments so border frame doesn't dilute interior edge score.
            let is_frame_edge = (ax <= 1.0 && bx <= 1.0)
                || (ax >= max_x - 1.0 && bx >= max_x - 1.0)
                || (ay <= 1.0 && by <= 1.0)
                || (ay >= max_y - 1.0 && by >= max_y - 1.0);
            if is_frame_edge {
                continue;
            }
            for s in 1..20 {
                let t = (s as f32) / 20.0;
                let sx = (ax + (bx - ax) * t).round().clamp(1.0, max_x - 1.0) as u32;
                let sy = (ay + (by - ay) * t).round().clamp(1.0, max_y - 1.0) as u32;
                let mut local_peak = 0u16;
                for dy in -2_i32..=2 {
                    for dx in -2_i32..=2 {
                        let px = (sx as i32 + dx).clamp(0, (pw - 1) as i32) as u32;
                        let py = (sy as i32 + dy).clamp(0, (ph - 1) as i32) as u32;
                        local_peak = local_peak.max(sobel.get_pixel(px, py).0[0]);
                    }
                }
                edge_grad_sum += f32::from(local_peak);
                edge_samples += 1;
            }
        }
        let edge_score = if edge_samples > 0 {
            edge_grad_sum / (edge_samples as f32)
        } else {
            0.0
        };

        let score = edge_score + contrast * 1.4 + area_ratio * 25.0;
        Some(QuadCandidate {
            corners: ordered,
            score,
        })
    }

    fn extract_quad_from_mask(
        mask: &mut GrayImage,
        closed_luma: &GrayImage,
        sobel: &image::ImageBuffer<Luma<u16>, Vec<u16>>,
    ) -> Option<QuadCandidate> {
        let (pw, ph) = mask.dimensions();
        for x in 0..pw {
            mask.put_pixel(x, 0, Luma([0]));
            mask.put_pixel(x, ph.saturating_sub(1), Luma([0]));
        }
        for y in 0..ph {
            mask.put_pixel(0, y, Luma([0]));
            mask.put_pixel(pw.saturating_sub(1), y, Luma([0]));
        }

        let contours = find_contours_with_threshold::<i32>(mask, 127);
        let img_area = f64::from(pw) * f64::from(ph);
        let best_contour = contours
            .into_iter()
            .filter(|c| contour_area(&c.points) >= img_area * 0.20)
            .max_by(|a, b| contour_area(&a.points).total_cmp(&contour_area(&b.points)))?;

        let hull = convex_hull(best_contour.points);
        if hull.len() < 4 {
            return None;
        }
        let perim = arc_length(&hull, true);
        let mut best: Option<QuadCandidate> = None;

        for step_i in 1..=9 {
            let eps = perim * (0.012 + (step_i as f64) * 0.008);
            let poly = Self::simplify_closed_convex_hull(&hull, eps.max(1.0));
            if (4..=10).contains(&poly.len())
                && let Some(pts) = Self::fit_quad_from_convex_poly(&poly, pw, ph)
                && let Some(cand) = Self::evaluate_quad_candidate(pts, closed_luma, sobel, pw, ph)
            {
                best = Some(match best {
                    Some(prev) if prev.score >= cand.score => prev,
                    _ => cand,
                });
                if poly.len() == 4 {
                    break;
                }
            }
        }
        best
    }

    /// Simplifies a closed convex hull starting from two antipodal corners so corners are never chopped.
    fn simplify_closed_convex_hull(hull: &[Point<i32>], eps: f64) -> Vec<Point<i32>> {
        let n = hull.len();
        if n <= 4 {
            return hull.to_vec();
        }
        let dist2 = |a: Point<i32>, b: Point<i32>| -> i64 {
            let dx = i64::from(a.x) - i64::from(b.x);
            let dy = i64::from(a.y) - i64::from(b.y);
            dx * dx + dy * dy
        };
        let farthest_from = |idx: usize| -> usize {
            let origin = hull[idx];
            (0..n)
                .max_by_key(|&i| dist2(origin, hull[i]))
                .unwrap_or(0)
        };
        let a = farthest_from(0);
        let b = farthest_from(a);
        let a_refined = farthest_from(b);
        let (start, mid) = if a_refined != b { (a_refined, b) } else { (a, b) };
        if start == mid {
            return hull.to_vec();
        }

        let mut arc1 = Vec::new();
        let mut i = start;
        loop {
            arc1.push(hull[i]);
            if i == mid {
                break;
            }
            i = (i + 1) % n;
        }

        let mut arc2 = Vec::new();
        let mut j = mid;
        loop {
            arc2.push(hull[j]);
            if j == start {
                break;
            }
            j = (j + 1) % n;
        }

        let mut s1 = approximate_polygon_dp(&arc1, eps, false);
        let mut s2 = approximate_polygon_dp(&arc2, eps, false);
        s1.pop();
        s2.pop();
        s1.extend(s2);
        s1
    }
}

impl ImageProcessor for PureRustImageProcessor {
    fn load_validated_image(&self, path: &Path) -> AppResult<Vec<u8>> {
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !SupportedImageFormat::is_supported_extension(ext) {
            return Err(AppError::Validation(format!(
                "Unsupported image extension: .{ext}"
            )));
        }
        let raw = std::fs::read(path)?;
        let decoded = image::load_from_memory(&raw)?;
        Self::encode_png(&decoded)
    }

    fn detect_document_quad(&self, image_bytes: &[u8]) -> AppResult<QuadPoints> {
        let img = image::load_from_memory(image_bytes)?;
        let (orig_w, orig_h) = img.dimensions();
        if orig_w < 32 || orig_h < 32 {
            return Ok(QuadPoints::default());
        }

        let max_side = orig_w.max(orig_h);
        let (pw, ph) = if max_side > 360 {
            let scale = 360.0 / (max_side as f32);
            (
                ((orig_w as f32) * scale).round().max(32.0) as u32,
                ((orig_h as f32) * scale).round().max(32.0) as u32,
            )
        } else {
            (orig_w, orig_h)
        };

        let proxy_rgb = img
            .resize_exact(pw, ph, FilterType::Triangle)
            .to_rgb8();
        let proxy_luma = DynamicImage::ImageRgb8(proxy_rgb.clone()).to_luma8();
        let closed_luma = Self::morph_close_gray(&proxy_luma, 2);

        // Build paper whiteness map subtracting warm yellow/brown desk tones so wooden/mat backgrounds drop out.
        let whiteness_raw: Vec<u8> = proxy_rgb
            .pixels()
            .map(|px| {
                let r = i16::from(px[0]);
                let g = i16::from(px[1]);
                let b = i16::from(px[2]);
                let max_c = r.max(g).max(b);
                let min_c = r.min(g).min(b);
                let chroma = max_c - min_c;
                let warm_cast = (r - b).max(0) + (g - b).max(0);
                let y = (r * 30 + g * 59 + b * 11) / 100;
                (y - (chroma * 65) / 100 - warm_cast).clamp(0, 255) as u8
            })
            .collect();
        let whiteness_gray = ImageBuffer::from_raw(pw, ph, whiteness_raw)
            .unwrap_or_else(|| closed_luma.clone());
        let closed_whiteness = Self::morph_close_gray(&whiteness_gray, 2);
        let sobel_white = sobel_gradient_map(&closed_whiteness, |p| p);
        let sobel_luma = sobel_gradient_map(&closed_luma, |p| p);

        // Combine sobel from whiteness & luma so true neutral-paper borders score highest.
        let combined_sobel_raw: Vec<u16> = sobel_white
            .as_raw()
            .iter()
            .zip(sobel_luma.as_raw().iter())
            .map(|(&sw, &sl)| sw.saturating_add(sl / 2))
            .collect();
        let sobel = ImageBuffer::from_raw(pw, ph, combined_sobel_raw).unwrap_or(sobel_luma);

        // Shadow-lifted gamma closed luma keeps shaded paper edges connected against dark desk frames.
        let shadow_lifted_raw: Vec<u8> = closed_luma
            .as_raw()
            .iter()
            .map(|&v| ((f32::from(v) / 255.0).powf(0.42) * 255.0).round().clamp(0.0, 255.0) as u8)
            .collect();
        let shadow_lifted = ImageBuffer::from_raw(pw, ph, shadow_lifted_raw)
            .unwrap_or_else(|| closed_luma.clone());

        let t_luma = otsu_level(&closed_luma);
        let t_lifted = otsu_level(&shadow_lifted);
        let t_white = otsu_level(&closed_whiteness);

        let build_mask = |src: &GrayImage, thresh: u8| -> GrayImage {
            let raw: Vec<u8> = src
                .as_raw()
                .iter()
                .map(|&v| if v > thresh { 255 } else { 0 })
                .collect();
            ImageBuffer::from_raw(pw, ph, raw).unwrap_or_else(|| GrayImage::new(pw, ph))
        };

        let mut masks = [
            (build_mask(&closed_whiteness, t_white), &closed_whiteness),
            (build_mask(&shadow_lifted, t_lifted), &closed_whiteness),
            (build_mask(&closed_luma, t_luma), &closed_whiteness),
        ];

        let mut best_candidate: Option<QuadCandidate> = None;
        for (mask, score_surface) in &mut masks {
            if let Some(cand) = Self::extract_quad_from_mask(mask, score_surface, &sobel) {
                best_candidate = Some(match best_candidate {
                    Some(prev) if prev.score >= cand.score => prev,
                    _ => cand,
                });
            }
        }

        let Some(chosen) = best_candidate else {
            return Ok(QuadPoints::default());
        };

        let denom_w = (pw.saturating_sub(1)).max(1) as f32;
        let denom_h = (ph.saturating_sub(1)).max(1) as f32;
        let norm = |p: (f32, f32)| NormalizedPoint {
            x: (p.0 / denom_w).clamp(0.0, 1.0),
            y: (p.1 / denom_h).clamp(0.0, 1.0),
        };

        let mut quad = QuadPoints {
            top_left: norm(chosen.corners[0]),
            top_right: norm(chosen.corners[1]),
            bottom_right: norm(chosen.corners[2]),
            bottom_left: norm(chosen.corners[3]),
        };

        // Shave a subtle 0.8% border inset on interior-detected edges to drop desk-transition fringes.
        let inset = 0.008_f32;
        if quad.top_left.x > 0.02 {
            quad.top_left.x = (quad.top_left.x + inset).min(0.45);
        }
        if quad.bottom_left.x > 0.02 {
            quad.bottom_left.x = (quad.bottom_left.x + inset).min(0.45);
        }
        if quad.top_right.x < 0.98 {
            quad.top_right.x = (quad.top_right.x - inset).max(0.55);
        }
        if quad.bottom_right.x < 0.98 {
            quad.bottom_right.x = (quad.bottom_right.x - inset).max(0.55);
        }
        if quad.top_left.y > 0.02 {
            quad.top_left.y = (quad.top_left.y + inset).min(0.45);
        }
        if quad.top_right.y > 0.02 {
            quad.top_right.y = (quad.top_right.y + inset).min(0.45);
        }
        if quad.bottom_left.y < 0.98 {
            quad.bottom_left.y = (quad.bottom_left.y - inset).max(0.55);
        }
        if quad.bottom_right.y < 0.98 {
            quad.bottom_right.y = (quad.bottom_right.y - inset).max(0.55);
        }

        Ok(quad)
    }

    fn perspective_warp_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>> {
        if Self::is_full_frame_quad(quad) {
            return Ok(image_bytes.to_vec());
        }
        let img = image::load_from_memory(image_bytes)?;
        let rgb = img.to_rgb8();
        let (w, h) = rgb.dimensions();
        let max_x = w.saturating_sub(1) as f32;
        let max_y = h.saturating_sub(1) as f32;

        let to_px = |pt: NormalizedPoint| -> (f32, f32) {
            (
                (pt.x.clamp(0.0, 1.0)) * max_x,
                (pt.y.clamp(0.0, 1.0)) * max_y,
            )
        };
        let tl = to_px(quad.top_left);
        let tr = to_px(quad.top_right);
        let br = to_px(quad.bottom_right);
        let bl = to_px(quad.bottom_left);

        let dist = |a: (f32, f32), b: (f32, f32)| -> f32 {
            ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt()
        };
        let out_w = dist(tl, tr).max(dist(bl, br)).round().clamp(32.0, 8192.0) as u32;
        let out_h = dist(tl, bl).max(dist(tr, br)).round().clamp(32.0, 8192.0) as u32;

        let src_pts = [tl, tr, br, bl];
        let dst_pts = [
            (0.0_f32, 0.0_f32),
            ((out_w.saturating_sub(1)) as f32, 0.0_f32),
            ((out_w.saturating_sub(1)) as f32, (out_h.saturating_sub(1)) as f32),
            (0.0_f32, (out_h.saturating_sub(1)) as f32),
        ];

        let proj = Projection::from_control_points(src_pts, dst_pts)
            .ok_or_else(|| AppError::Validation("Degenerate quad corners cannot be warped".into()))?;
        let mut warped = ImageBuffer::from_pixel(out_w, out_h, Rgb([255u8, 255u8, 255u8]));
        warp_into(
            &rgb,
            &proj,
            Interpolation::Bicubic,
            Rgb([255u8, 255u8, 255u8]),
            &mut warped,
        );
        Self::encode_png(&DynamicImage::ImageRgb8(warped))
    }

    fn crop_rect(&self, image_bytes: &[u8], rect: &SelectionRect) -> AppResult<Vec<u8>> {
        if !rect.is_valid_selection() {
            return Err(AppError::Validation(
                "Selection rectangle must be larger than 3x3 pixels".into(),
            ));
        }
        let img = image::load_from_memory(image_bytes)?;
        let (img_w, img_h) = img.dimensions();
        let x = (rect.x.max(0.0) as u32).min(img_w.saturating_sub(1));
        let y = (rect.y.max(0.0) as u32).min(img_h.saturating_sub(1));
        let w = (rect.width.round() as u32).clamp(1, img_w.saturating_sub(x).max(1));
        let h = (rect.height.round() as u32).clamp(1, img_h.saturating_sub(y).max(1));
        let cropped = img.crop_imm(x, y, w, h);
        Self::encode_png(&cropped)
    }

    fn crop_normalized_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>> {
        self.perspective_warp_quad(image_bytes, quad)
    }

    fn enhance_page_with_quad(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        quad: &QuadPoints,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>> {
        let rectified_bytes = self.perspective_warp_quad(image_bytes, quad)?;
        let img = image::load_from_memory(&rectified_bytes)?;
        let rotated = Self::apply_rotation(img, rotation_deg);
        let filtered = Self::apply_filter(rotated, filter);
        Self::encode_png(&filtered)
    }

    fn enhance_page(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>> {
        self.enhance_page_with_quad(image_bytes, rotation_deg, &QuadPoints::default(), filter)
    }

    fn make_thumbnail_png(&self, image_bytes: &[u8], max_edge: u32) -> AppResult<Vec<u8>> {
        let img = image::load_from_memory(image_bytes)?;
        let thumb = img.thumbnail(max_edge.max(32), max_edge.max(32));
        Self::encode_png(&thumb)
    }

    fn encode_jpeg(&self, image_bytes: &[u8], quality: u8) -> AppResult<Vec<u8>> {
        let img = image::load_from_memory(image_bytes)?;
        let rgb = img.to_rgb8();
        let (w, h) = rgb.dimensions();
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, quality.clamp(10, 100));
        enc.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
        Ok(out)
    }

    fn encode_base64(&self, image_bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(image_bytes)
    }

    fn to_png_data_url(&self, png_bytes: &[u8]) -> String {
        format!("data:image/png;base64,{}", self.encode_base64(png_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_and_enhance_pipeline_works_across_filters() -> AppResult<()> {
        let proc = PureRustImageProcessor;
        let sample = PureRustImageProcessor::generate_sample_scan_png(400, 300)?;

        let too_small = SelectionRect {
            x: 10.0,
            y: 10.0,
            width: 3.0,
            height: 20.0,
            ..Default::default()
        };
        assert!(proc.crop_rect(&sample, &too_small).is_err());

        let valid_rect = SelectionRect {
            x: 20.0,
            y: 20.0,
            width: 160.0,
            height: 120.0,
            ..Default::default()
        };
        let cropped = proc.crop_rect(&sample, &valid_rect)?;
        let decoded = image::load_from_memory(&cropped)?;
        assert_eq!(decoded.dimensions(), (160, 120));

        for filter in [
            FilterPreset::Original,
            FilterPreset::AutoEnhance,
            FilterPreset::MagicColor,
            FilterPreset::Grayscale,
            FilterPreset::BlackAndWhite,
        ] {
            let out = proc.enhance_page(&cropped, 90, filter)?;
            let rot_img = image::load_from_memory(&out)?;
            assert_eq!(rot_img.dimensions(), (120, 160));
        }
        Ok(())
    }

    #[test]
    fn detects_shadowed_paper_quad_and_whitens_uneven_lighting() -> AppResult<()> {
        // Synthetic dark desk (600x800) containing a tilted & heavily shadowed lined notebook sheet.
        let (w, h) = (600u32, 800u32);
        let mut img = RgbImage::from_pixel(w, h, Rgb([14, 15, 18]));

        // Fill paper trapezoid: corners roughly (42, 48), (546, 56), (558, 750), (34, 742).
        for y in 48..750 {
            let ty = (y - 48) as f32 / (750.0 - 48.0);
            let x_left = (42.0 + (34.0 - 42.0) * ty).round() as u32;
            let x_right = (546.0 + (558.0 - 546.0) * ty).round() as u32;
            for x in x_left..=x_right {
                // Strong radial/corner shadow illumination gradient across paper (65..205).
                let dx = (x as f32 - 220.0) / 360.0;
                let dy = (y as f32 - 360.0) / 420.0;
                let light = (202.0 - (dx * dx + dy * dy) * 95.0).clamp(68.0, 210.0);
                let r = (light * 0.90) as u8;
                let g = (light * 0.95) as u8;
                let b = light as u8;
                img.put_pixel(x, y, Rgb([r, g, b]));
            }
            // Ruled horizontal notebook lines every 32 px & simulated dark ink dashes
            if y > 90 && (y - 90) % 32 == 0 {
                for x in (x_left + 12)..x_right.saturating_sub(12) {
                    let cur = img.get_pixel(x, y).0;
                    img.put_pixel(x, y, Rgb([cur[0] / 2, cur[1] / 2, cur[2] / 2]));
                }
            }
            if y > 110 && (y % 32 == 20 || y % 32 == 21) && y < 700 {
                for x in (x_left + 70)..(x_right.saturating_sub(80)) {
                    if (x / 9) % 4 != 0 {
                        img.put_pixel(x, y, Rgb([22, 26, 36]));
                    }
                }
            }
        }

        let raw_png = PureRustImageProcessor::encode_png(&DynamicImage::ImageRgb8(img))?;
        let proc = PureRustImageProcessor;
        let quad = proc.detect_document_quad(&raw_png)?;
        assert!(!PureRustImageProcessor::is_full_frame_quad(&quad));
        assert!(quad.top_left.x > 0.03 && quad.top_left.x < 0.14);
        assert!(quad.top_right.x > 0.85 && quad.top_right.x < 0.96);

        let cleaned = proc.enhance_page_with_quad(&raw_png, 0, &quad, FilterPreset::MagicColor)?;
        let out_rgb = image::load_from_memory(&cleaned)?.to_rgb8();
        let (ow, oh) = out_rgb.dimensions();
        assert!(ow > 440 && oh > 600);

        // Verify paper interior (non-ink background) was whitened to #FFFFFF and dark desk border removed.
        let mut pure_white_px = 0u64;
        let total = u64::from(ow) * u64::from(oh);
        for px in out_rgb.pixels() {
            if px[0] >= 250 && px[1] >= 250 && px[2] >= 250 {
                pure_white_px += 1;
            }
        }
        assert!(pure_white_px * 100 / total >= 65);

        let jpg = proc.encode_jpeg(&cleaned, 85)?;
        assert!(jpg.len() > 100 && jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
        Ok(())
    }
}
