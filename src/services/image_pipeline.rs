//! Pure-Rust document scan image processing pipeline:
//! validation, automatic paper boundary detection, perspective warp,
//! local illumination normalization (shadow removal), enhancement filters, cropping, and encoding.

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder};
use image::imageops::FilterType;
use image::{
    DynamicImage, ExtendedColorType, GenericImageView, GrayImage, ImageBuffer, ImageDecoder,
    ImageEncoder, ImageReader, Luma, Rgb, RgbImage,
};
use imageproc::contours::find_contours_with_threshold;
use imageproc::contrast::otsu_level;
use imageproc::edges::canny;
use imageproc::filter::gaussian_blur_f32;
use imageproc::geometric_transformations::{warp_into, Interpolation, Projection};
use imageproc::geometry::{approximate_polygon_dp, arc_length, contour_area, convex_hull};
use imageproc::gradients::{horizontal_sobel, vertical_sobel};
use imageproc::point::Point;

/// Maximum working/storage long edge (`~2600px` = 5+ MP, crisp A4 print detail without stalling 22MP+ phone cameras).
const MAX_SCAN_LONG_EDGE: u32 = 2600;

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

    /// Encodes a downscaled JPEG `data:image/jpeg;base64,...` preview URL so large scans render instantaneously in UI.
    fn to_preview_data_url(&self, image_bytes: &[u8], max_edge: u32) -> String;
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
    /// Encodes a `DynamicImage` into fast-compressed PNG bytes cleanly.
    pub fn encode_png(img: &DynamicImage) -> AppResult<Vec<u8>> {
        let rgb = img.to_rgb8();
        let (w, h) = rgb.dimensions();
        let mut cursor = Cursor::new(Vec::new());
        let enc = PngEncoder::new_with_quality(
            &mut cursor,
            CompressionType::Fast,
            PngFilterType::Sub,
        );
        enc.write_image(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)?;
        Ok(cursor.into_inner())
    }

    /// Reads and validates an image file on disk into an EXIF-oriented, resolution-bounded `DynamicImage`.
    pub fn decode_validated_image(&self, path: &Path) -> AppResult<DynamicImage> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !SupportedImageFormat::is_supported_extension(ext) {
            return Err(AppError::Validation(format!(
                "Unsupported file extension '.{ext}' on '{name}'"
            )));
        }
        let raw = std::fs::read(path).map_err(|e| {
            AppError::Validation(format!("Cannot read file '{name}': {e}"))
        })?;
        Self::decode_validated_bytes(&raw, name)
    }

    /// Decodes image bytes using magic-byte sniffing, applies EXIF orientation, and caps giant camera resolutions.
    pub fn decode_validated_bytes(raw: &[u8], label: &str) -> AppResult<DynamicImage> {
        if raw.is_empty() {
            return Err(AppError::Validation(format!(
                "Image file '{label}' is empty (0 bytes)"
            )));
        }
        if let Some(hint) = Self::detect_unsupported_container_hint(raw) {
            return Err(AppError::Validation(format!(
                "File '{label}' uses unsupported container ({hint}); please convert it to standard JPG or PNG"
            )));
        }

        let reader = ImageReader::new(Cursor::new(raw))
            .with_guessed_format()
            .map_err(|e| {
                AppError::Validation(format!("Cannot inspect header of '{label}': {e}"))
            })?;
        let mut decoder = reader.into_decoder().map_err(|e| {
            AppError::Validation(format!(
                "Unsupported or corrupted image data in '{label}': {e}"
            ))
        })?;
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut decoded = DynamicImage::from_decoder(decoder).map_err(|e| {
            AppError::Validation(format!("Failed decoding '{label}': {e}"))
        })?;
        decoded.apply_orientation(orientation);

        let (w, h) = decoded.dimensions();
        if w == 0 || h == 0 {
            return Err(AppError::Validation(format!(
                "Image '{label}' has zero dimensions"
            )));
        }
        if w.max(h) > MAX_SCAN_LONG_EDGE {
            decoded = decoded.resize(MAX_SCAN_LONG_EDGE, MAX_SCAN_LONG_EDGE, FilterType::Lanczos3);
        }
        Ok(decoded)
    }

    fn detect_unsupported_container_hint(raw: &[u8]) -> Option<&'static str> {
        if raw.len() >= 12 && &raw[4..8] == b"ftyp" {
            let brand = &raw[8..12];
            if matches!(brand, b"heic" | b"heix" | b"hevc" | b"mif1" | b"msf1") {
                return Some("HEIC/HEIF");
            }
            if matches!(brand, b"avif" | b"avis") {
                return Some("AVIF");
            }
        }
        if raw.starts_with(b"%PDF") {
            return Some("PDF document");
        }
        if raw.starts_with(b"PK\x03\x04") {
            return Some("ZIP/Office archive");
        }
        None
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
        let mut y_div_u8 = vec![0u8; total];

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
            let yd = 0.299 * dr + 0.587 * dg + 0.114 * db;
            y_div_map[i] = yd;
            y_div_u8[i] = yd.round().clamp(0.0, 255.0) as u8;
        }

        // Wide neighborhood paper average (~0.7% of long edge) captures multi-pixel dark stroke dips
        // (ruled lines, printed "No./Date:", checkbox edges) that a 3x3 high-pass alone misses.
        let smooth_r = ((w.max(h) as f32) * 0.007).round().clamp(4.0, 14.0) as usize;
        let y_smooth_u8 = Self::box_blur_plane(&y_div_u8, w, h, smooth_r);

        // 3x3 Gaussian-weighted local mean for crisp fine high-pass edge definition.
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

        let border_px = if w.max(h) >= 800 {
            ((w.min(h) as f32) * 0.0045).round().clamp(3.0, 8.0) as usize
        } else {
            0
        };

        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let idx = i * 3;
                let sr = f32::from(src[idx]);
                let sg = f32::from(src[idx + 1]);
                let sb = f32::from(src[idx + 2]);
                let dr = div_rgb[idx];
                let dg = div_rgb[idx + 1];
                let db = div_rgb[idx + 2];
                let y_div = y_div_map[i];
                let y_blur = y_blur_map[i];
                let y_smooth = f32::from(y_smooth_u8[i]);
                let bg_luma = 0.299 * bg_r[i] + 0.587 * bg_g[i] + 0.114 * bg_b[i];

                let dist_edge = x
                    .min(w.saturating_sub(1 + x))
                    .min(y)
                    .min(h.saturating_sub(1 + y));
                let edge_ramp = if border_px > 0 && dist_edge < border_px * 2 {
                    (dist_edge as f32) / ((border_px * 2) as f32)
                } else {
                    1.0
                };

                // Attenuate micro-sharpening inside deep shadows, and apply local-dip stroke recovery
                // selectively to lighter thin strokes so cursive loops ('e','a',logos) stay open & crisp.
                let sharp_gain = 0.65 * ((bg_luma - 32.0) / 110.0).clamp(0.25, 1.0) * edge_ramp;
                let local_dip = (y_smooth - y_div).max(0.0);
                let thin_stroke_weight = ((y_div - 95.0) / 110.0).clamp(0.25, 1.0) * edge_ramp;
                let fine_detail = (y_div - y_blur).clamp(-35.0, 25.0);
                let effective = (y_div
                    - local_dip * (0.72 * thin_stroke_weight)
                    + fine_detail * sharp_gain)
                    .clamp(0.0, 255.0);

                // Cleanly dissolve 3-7px dark paper/desk/spine crease hairlines touching the extreme outer frame.
                let is_outer_fringe = border_px > 0
                    && (dist_edge < border_px.min(4)
                        || (dist_edge < border_px && (bg_luma < 192.0 || y_div >= 105.0)));
                let is_clean_paper = is_outer_fringe
                    || (effective >= 210.0 && local_dip < 14.0)
                    || (y_div >= 218.0 && local_dip < 11.0)
                    || (y_div >= 234.0 && local_dip < 14.5);

                match filter {
                    FilterPreset::Original => {}
                    FilterPreset::Grayscale => {
                        let y_sharp = (y_div + sharp_gain * fine_detail).clamp(0.0, 255.0);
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
                        // Crisp monochrome scan with open glyph interiors and spotless white paper.
                        let bw = if is_clean_paper {
                            255
                        } else {
                            let norm = ((effective - 86.0) / (205.0 - 86.0)).clamp(0.0, 1.0);
                            (norm.powf(2.25) * 255.0).round().clamp(0.0, 255.0) as u8
                        };
                        out[idx] = bw;
                        out[idx + 1] = bw;
                        out[idx + 2] = bw;
                    }
                    FilterPreset::AutoEnhance => {
                        // Shadow-free natural document enhancement keeping smooth tone transitions.
                        if is_clean_paper {
                            out[idx] = 255;
                            out[idx + 1] = 255;
                            out[idx + 2] = 255;
                        } else {
                            let norm = ((effective - 56.0) / (212.0 - 56.0)).clamp(0.0, 1.0);
                            let target_y = norm.powf(1.70) * 255.0;
                            let delta = target_y - y_div;
                            out[idx] = ((dr * 0.90 + sr * 0.10) + delta * 0.90)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                            out[idx + 1] = ((dg * 0.90 + sg * 0.10) + delta * 0.90)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                            out[idx + 2] = ((db * 0.90 + sb * 0.10) + delta * 0.90)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                        }
                    }
                    FilterPreset::MagicColor => {
                        // CamScanner Magic Color parity: #FFFFFF paper, open sharp ink, solid thin lines & colors.
                        if is_clean_paper {
                            out[idx] = 255;
                            out[idx + 1] = 255;
                            out[idx + 2] = 255;
                        } else {
                            let norm = ((effective - 80.0) / (207.0 - 80.0)).clamp(0.0, 1.0);
                            let mapped = norm.powf(2.15);
                            let target_y = mapped * 255.0;
                            let sat = 1.15 * (1.0 - mapped).clamp(0.0, 1.0);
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
        let px = (dax * c2 - c1 * dbx) / denom;
        let py = (day * c2 - c1 * dby) / denom;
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

    fn max_corner_cos_deviation(q: &[(f32, f32); 4]) -> f32 {
        let mut max_abs_cos = 0.0_f32;
        for i in 0..4 {
            let prev = q[(i + 3) % 4];
            let curr = q[i];
            let next = q[(i + 1) % 4];
            let v1 = (prev.0 - curr.0, prev.1 - curr.1);
            let v2 = (next.0 - curr.0, next.1 - curr.1);
            let n1 = (v1.0 * v1.0 + v1.1 * v1.1).sqrt();
            let n2 = (v2.0 * v2.0 + v2.1 * v2.1).sqrt();
            if n1 < 1e-3 || n2 < 1e-3 {
                return 1.0;
            }
            let cos_a = ((v1.0 * v2.0 + v1.1 * v2.1) / (n1 * n2)).abs();
            max_abs_cos = max_abs_cos.max(cos_a);
        }
        max_abs_cos
    }

    fn segment_directional_continuity(
        a: (f32, f32),
        b: (f32, f32),
        dir_grad: &ImageBuffer<Luma<i16>, Vec<i16>>,
        edges: &GrayImage,
        pw: u32,
        ph: u32,
        is_horizontal: bool,
    ) -> f32 {
        let mut hits = 0u32;
        let samples = 20u32;
        let max_x = pw.saturating_sub(1) as i32;
        let max_y = ph.saturating_sub(1) as i32;
        for k in 1..samples {
            let f = (k as f32) / (samples as f32);
            let px = (a.0 + (b.0 - a.0) * f).round() as i32;
            let py = (a.1 + (b.1 - a.1) * f).round() as i32;
            let mut matched = false;
            for off in -2..=2 {
                let (sx, sy) = if is_horizontal {
                    (px.clamp(1, (max_x - 1).max(1)) as u32, (py + off).clamp(1, (max_y - 1).max(1)) as u32)
                } else {
                    ((px + off).clamp(1, (max_x - 1).max(1)) as u32, py.clamp(1, (max_y - 1).max(1)) as u32)
                };
                if i32::from(dir_grad.get_pixel(sx, sy).0[0]).abs() >= 9
                    || edges.get_pixel(sx, sy).0[0] > 0
                {
                    matched = true;
                    break;
                }
            }
            if matched {
                hits += 1;
            }
        }
        (hits as f32) / ((samples - 1) as f32)
    }

    /// Unified geometric + margin-uniformity scorer favoring true paper sheets even on light/textured marble.
    #[allow(clippy::too_many_arguments)]
    fn score_quad_unified(
        mut corners: [(f32, f32); 4],
        proxy_luma: &GrayImage,
        gx: &ImageBuffer<Luma<i16>, Vec<i16>>,
        gy: &ImageBuffer<Luma<i16>, Vec<i16>>,
        edges: &GrayImage,
        pw: u32,
        ph: u32,
        is_radon: bool,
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
        if !(0.22..=0.97).contains(&area_ratio) {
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

        let max_cos = if is_radon { 0.22 } else { 0.26 };
        if Self::max_corner_cos_deviation(&ordered) > max_cos {
            return None;
        }

        let [tl, tr, br, bl] = ordered;
        let is_frame_h = |a: (f32, f32), b: (f32, f32), y_lim: f32| -> bool {
            (a.1 <= 2.0 && b.1 <= 2.0) || (a.1 >= y_lim - 2.0 && b.1 >= y_lim - 2.0)
        };
        let is_frame_v = |a: (f32, f32), b: (f32, f32), x_lim: f32| -> bool {
            (a.0 <= 2.0 && b.0 <= 2.0) || (a.0 >= x_lim - 2.0 && b.0 >= x_lim - 2.0)
        };

        let f_top = is_frame_h(tl, tr, max_y);
        let f_bot = is_frame_h(bl, br, max_y);
        let f_left = is_frame_v(tl, bl, max_x);
        let f_right = is_frame_v(tr, br, max_x);

        let ct = if f_top {
            0.55
        } else {
            Self::segment_directional_continuity(tl, tr, gy, edges, pw, ph, true)
        };
        let cb = if f_bot {
            0.55
        } else {
            Self::segment_directional_continuity(bl, br, gy, edges, pw, ph, true)
        };
        let cl = if f_left {
            0.55
        } else {
            Self::segment_directional_continuity(tl, bl, gx, edges, pw, ph, false)
        };
        let cr = if f_right {
            0.55
        } else {
            Self::segment_directional_continuity(tr, br, gx, edges, pw, ph, false)
        };
        let min_c = ct.min(cb).min(cl).min(cr);
        let avg_c = (ct + cb + cl + cr) * 0.25;
        if min_c < 0.35 || avg_c < 0.50 {
            return None;
        }

        let top_ang = (tr.1 - tl.1).atan2((tr.0 - tl.0).max(1.0));
        let bot_ang = (br.1 - bl.1).atan2((br.0 - bl.0).max(1.0));
        let left_ang = (bl.0 - tl.0).atan2((bl.1 - tl.1).max(1.0));
        let right_ang = (br.0 - tr.0).atan2((br.1 - tr.1).max(1.0));
        let para_err = (top_ang - bot_ang).abs() + (left_ang - right_ang).abs();

        let mut in_sum = 0.0_f32;
        let mut out_sum = 0.0_f32;
        let mut in_luma = 0.0_f32;
        let mut out_luma = 0.0_f32;
        let mut in_rough_max = 0.0_f32;
        let mut in_var_sum = 0.0_f32;
        let mut cnt = 0u32;
        let mut interior_sides = 0u32;
        let mut frame_sides = 0u32;
        let mut no_desk_evidence_penalty = 0.0_f32;
        let mut side_contrast_bonus = 0.0_f32;

        for &(a, b, nx, ny, is_frame) in &[
            (tl, tr, 0.0_f32, 1.0_f32, f_top),
            (bl, br, 0.0, -1.0, f_bot),
            (tl, bl, 1.0, 0.0, f_left),
            (tr, br, -1.0, 0.0, f_right),
        ] {
            if is_frame {
                frame_sides += 1;
                let mut f_in = 0.0_f32;
                let mut f_cnt = 0u32;
                for k in 2..14 {
                    let f = (k as f32) / 16.0;
                    let ix = (a.0 + (b.0 - a.0) * f + nx * 6.0)
                        .round()
                        .clamp(1.0, (pw.saturating_sub(2)) as f32) as u32;
                    let iy = (a.1 + (b.1 - a.1) * f + ny * 6.0)
                        .round()
                        .clamp(1.0, (ph.saturating_sub(2)) as f32) as u32;
                    f_in += f32::from(proxy_luma.get_pixel(ix, iy).0[0]);
                    f_cnt += 1;
                }
                let mean_in = f_in / (f_cnt.max(1) as f32);
                if mean_in < 110.0 {
                    return None;
                }
                continue;
            }

            interior_sides += 1;
            let mut s_in_vals: Vec<f32> = Vec::with_capacity(36);
            let mut s_out_vals: Vec<f32> = Vec::with_capacity(36);
            let mut s_in_grad = 0.0_f32;
            let mut s_out_grad = 0.0_f32;
            let mut s_cnt = 0u32;
            for k in 2..14 {
                let f = (k as f32) / 16.0;
                for dist in [5.0_f32, 9.0, 13.0] {
                    let ix = (a.0 + (b.0 - a.0) * f + nx * dist)
                        .round()
                        .clamp(1.0, (pw.saturating_sub(2)) as f32) as u32;
                    let iy = (a.1 + (b.1 - a.1) * f + ny * dist)
                        .round()
                        .clamp(1.0, (ph.saturating_sub(2)) as f32) as u32;
                    let ox = (a.0 + (b.0 - a.0) * f - nx * dist)
                        .round()
                        .clamp(1.0, (pw.saturating_sub(2)) as f32) as u32;
                    let oy = (a.1 + (b.1 - a.1) * f - ny * dist)
                        .round()
                        .clamp(1.0, (ph.saturating_sub(2)) as f32) as u32;
                    let gi = gx
                        .get_pixel(ix, iy)
                        .0[0]
                        .abs()
                        .max(gy.get_pixel(ix, iy).0[0].abs()) as f32;
                    let go = gx
                        .get_pixel(ox, oy)
                        .0[0]
                        .abs()
                        .max(gy.get_pixel(ox, oy).0[0].abs()) as f32;
                    let li = f32::from(proxy_luma.get_pixel(ix, iy).0[0]);
                    let lo = f32::from(proxy_luma.get_pixel(ox, oy).0[0]);
                    s_in_vals.push(li);
                    s_out_vals.push(lo);
                    s_in_grad += gi;
                    s_out_grad += go;
                    s_cnt += 1;
                }
            }
            let sc = s_cnt.max(1) as f32;
            let m_in: f32 = s_in_vals.iter().sum::<f32>() / sc;
            let m_out: f32 = s_out_vals.iter().sum::<f32>() / sc;
            let std_in = (s_in_vals.iter().map(|v| (v - m_in).powi(2)).sum::<f32>() / sc).sqrt();
            let std_out = (s_out_vals.iter().map(|v| (v - m_out).powi(2)).sum::<f32>() / sc).sqrt();
            let m_gi = s_in_grad / sc;
            let m_go = s_out_grad / sc;
            let diff = m_in - m_out;

            in_rough_max = in_rough_max.max(m_gi);
            in_var_sum += std_in;
            in_luma += m_in;
            out_luma += m_out;
            in_sum += m_gi;
            out_sum += m_go;
            cnt += 1;

            // Real paper edges either brighten from desk->paper (diff >= 5) or transition from textured desk->smoother paper (std_in + 2.5 < std_out).
            let has_paper_transition = diff >= 5.0 || (std_in + 2.5 < std_out) || (m_gi + 1.5 < m_go);
            if !has_paper_transition && m_out > 120.0 {
                no_desk_evidence_penalty += 140.0;
            }
            // Only boost large dark-desk-to-paper transitions (like cloth/black desk), leaving bright textured desks to smoothness scoring.
            side_contrast_bonus += (diff - 22.0).clamp(0.0, 95.0) * 2.0;
        }

        let avg_in = if interior_sides > 0 {
            in_sum / (cnt.max(1) as f32)
        } else {
            0.0
        };
        let avg_out = if interior_sides > 0 {
            out_sum / (cnt.max(1) as f32)
        } else {
            0.0
        };
        let border_luma_diff = if interior_sides > 0 {
            (in_luma - out_luma) / (cnt.max(1) as f32)
        } else {
            0.0
        };

        // Strong weight on paper-margin smoothness (`avg_in`, `in_rough_max`, `in_var_sum`) beats veined marble,
        // while `side_contrast_bonus` + modest frame penalty handles close-up notebooks with dark top/bottom borders.
        let score = avg_c * 165.0
            + min_c * 95.0
            + side_contrast_bonus
            + border_luma_diff.clamp(0.0, 80.0) * 1.4
            + avg_out * 1.1
            + area_ratio * 40.0
            - avg_in * 6.0
            - in_rough_max * 4.5
            - in_var_sum * 1.5
            - no_desk_evidence_penalty
            - (frame_sides as f32) * 32.0
            - para_err * 95.0;

        Some(QuadCandidate {
            corners: ordered,
            score,
        })
    }

    fn find_directional_side_candidates(
        dir_grad: &ImageBuffer<Luma<i16>, Vec<i16>>,
        canny_edges: &GrayImage,
        pw: u32,
        ph: u32,
        is_horizontal: bool,
        near_start_half: bool,
    ) -> Vec<((f32, f32), (f32, f32))> {
        let w = pw as usize;
        let h = ph as usize;
        struct ScoredSide {
            pos: f32,
            p0: (f32, f32),
            p1: (f32, f32),
            score: f32,
        }
        let mut best_by_pos: Vec<ScoredSide> = Vec::new();

        let axis_len = if is_horizontal { ph } else { pw };
        let cross_len = if is_horizontal { pw } else { ph };
        let (p_lo, p_hi) = if near_start_half {
            ((axis_len as f32 * 0.006) as i32, (axis_len as f32 * 0.44) as i32)
        } else {
            ((axis_len as f32 * 0.56) as i32, (axis_len as f32 * 0.994) as i32)
        };

        let c_lo = (cross_len as f32) * 0.14;
        let c_hi = (cross_len as f32) * 0.86;
        let c_mid = (c_lo + c_hi) * 0.5;
        let zones = 12usize;

        for base_pos in p_lo..=p_hi {
            let mut best_for_pos = (((0.0_f32, 0.0_f32), (0.0_f32, 0.0_f32)), 0.0_f32);
            for step_t in -12..=12 {
                let slope = (step_t as f32 * 0.65).to_radians().tan();
                let mut zone_hits = 0u32;
                let mut grad_sum = 0.0_f32;
                let mut sign_sum = 0i32;

                for z in 0..zones {
                    let mut z_best_abs = 0i32;
                    let mut z_best_signed = 0i32;
                    let mut z_canny = false;
                    for sub in 0..3 {
                        let t = (z * 3 + sub) as f32 / ((zones * 3 - 1) as f32);
                        let u = c_lo + (c_hi - c_lo) * t;
                        let v = (base_pos as f32) + (u - c_mid) * slope;
                        let (cx, cy) = if is_horizontal {
                            (u.round() as i32, v.round() as i32)
                        } else {
                            (v.round() as i32, u.round() as i32)
                        };
                        if cx < 1 || cx >= (w as i32) - 1 || cy < 1 || cy >= (h as i32) - 1 {
                            continue;
                        }
                        for off in -1..=1 {
                            let (sx, sy) = if is_horizontal {
                                (cx as u32, (cy + off).clamp(0, (h as i32) - 1) as u32)
                            } else {
                                ((cx + off).clamp(0, (w as i32) - 1) as u32, cy as u32)
                            };
                            let raw_g = i32::from(dir_grad.get_pixel(sx, sy).0[0]);
                            let w_g = if off == 0 {
                                raw_g.abs()
                            } else {
                                (raw_g.abs() * 65) / 100
                            };
                            if w_g > z_best_abs {
                                z_best_abs = w_g;
                                z_best_signed = raw_g;
                            }
                            if canny_edges.get_pixel(sx, sy).0[0] > 0 {
                                z_canny = true;
                            }
                        }
                    }
                    if z_best_abs >= 12 || z_canny {
                        zone_hits += 1;
                    }
                    if z_best_signed >= 0 {
                        sign_sum += 1;
                    } else {
                        sign_sum -= 1;
                    }
                    grad_sum += (z_best_abs.min(120)) as f32;
                }

                if zone_hits < 6 {
                    continue;
                }
                let edge_consistency = (sign_sum.abs() as f32) / (zones as f32);
                let score = (zone_hits as f32) * 14.0
                    + (grad_sum / (zones as f32)) * 1.1
                    + edge_consistency * 20.0
                    - (slope.abs() * 10.0);

                if score > best_for_pos.1 {
                    let end_cross = cross_len.saturating_sub(1) as f32;
                    let p0 = if is_horizontal {
                        (0.0, (base_pos as f32) + (0.0 - c_mid) * slope)
                    } else {
                        ((base_pos as f32) + (0.0 - c_mid) * slope, 0.0)
                    };
                    let p1 = if is_horizontal {
                        (end_cross, (base_pos as f32) + (end_cross - c_mid) * slope)
                    } else {
                        ((base_pos as f32) + (end_cross - c_mid) * slope, end_cross)
                    };
                    best_for_pos = ((p0, p1), score);
                }
            }
            if best_for_pos.1 > 0.0 {
                best_by_pos.push(ScoredSide {
                    pos: base_pos as f32,
                    p0: best_for_pos.0 .0,
                    p1: best_for_pos.0 .1,
                    score: best_for_pos.1,
                });
            }
        }

        best_by_pos.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut picked = Vec::new();
        let mut used_pos: Vec<f32> = Vec::new();
        for cand in best_by_pos {
            if used_pos.iter().all(|&up| (up - cand.pos).abs() >= 7.0) {
                used_pos.push(cand.pos);
                picked.push((cand.p0, cand.p1));
                if picked.len() >= 12 {
                    break;
                }
            }
        }
        // Always include the outer camera-frame boundary as a fallback side for edge-to-edge notebooks.
        let end_axis = axis_len.saturating_sub(1) as f32;
        let end_cross = cross_len.saturating_sub(1) as f32;
        let frame_seg = match (is_horizontal, near_start_half) {
            (true, true) => ((0.0, 0.0), (end_cross, 0.0)),
            (true, false) => ((0.0, end_axis), (end_cross, end_axis)),
            (false, true) => ((0.0, 0.0), (0.0, end_axis)),
            (false, false) => ((end_cross, 0.0), (end_cross, end_axis)),
        };
        picked.push(frame_seg);
        picked
    }

    fn extract_quad_via_radon(
        proxy_luma: &GrayImage,
        gx: &ImageBuffer<Luma<i16>, Vec<i16>>,
        gy: &ImageBuffer<Luma<i16>, Vec<i16>>,
        edges: &GrayImage,
    ) -> Option<QuadCandidate> {
        let (pw, ph) = proxy_luma.dimensions();
        let top = Self::find_directional_side_candidates(gy, edges, pw, ph, true, true);
        let bot = Self::find_directional_side_candidates(gy, edges, pw, ph, true, false);
        let left = Self::find_directional_side_candidates(gx, edges, pw, ph, false, true);
        let right = Self::find_directional_side_candidates(gx, edges, pw, ph, false, false);

        if top.is_empty() || bot.is_empty() || left.is_empty() || right.is_empty() {
            return None;
        }

        let max_x = pw.saturating_sub(1) as f32;
        let max_y = ph.saturating_sub(1) as f32;
        let margin = 3.5_f32;
        let clamp_pt = |p: (f32, f32)| -> Option<(f32, f32)> {
            if p.0 < -margin || p.0 > max_x + margin || p.1 < -margin || p.1 > max_y + margin {
                None
            } else {
                Some((p.0.clamp(0.0, max_x), p.1.clamp(0.0, max_y)))
            }
        };

        let mut best: Option<QuadCandidate> = None;
        for &t_seg in &top {
            for &b_seg in &bot {
                for &l_seg in &left {
                    for &r_seg in &right {
                        let Some(tl) = Self::intersect_lines(t_seg.0, t_seg.1, l_seg.0, l_seg.1)
                            .and_then(clamp_pt)
                        else {
                            continue;
                        };
                        let Some(tr) = Self::intersect_lines(t_seg.0, t_seg.1, r_seg.0, r_seg.1)
                            .and_then(clamp_pt)
                        else {
                            continue;
                        };
                        let Some(br) = Self::intersect_lines(b_seg.0, b_seg.1, r_seg.0, r_seg.1)
                            .and_then(clamp_pt)
                        else {
                            continue;
                        };
                        let Some(bl) = Self::intersect_lines(b_seg.0, b_seg.1, l_seg.0, l_seg.1)
                            .and_then(clamp_pt)
                        else {
                            continue;
                        };

                        if let Some(cand) = Self::score_quad_unified(
                            [tl, tr, br, bl],
                            proxy_luma,
                            gx,
                            gy,
                            edges,
                            pw,
                            ph,
                            true,
                        ) {
                            best = Some(match best {
                                Some(prev) if prev.score >= cand.score => prev,
                                _ => cand,
                            });
                        }
                    }
                }
            }
        }
        best
    }

    fn extract_quad_from_mask(
        mask: &mut GrayImage,
        proxy_luma: &GrayImage,
        gx: &ImageBuffer<Luma<i16>, Vec<i16>>,
        gy: &ImageBuffer<Luma<i16>, Vec<i16>>,
        edges: &GrayImage,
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
                && let Some(cand) =
                    Self::score_quad_unified(pts, proxy_luma, gx, gy, edges, pw, ph, false)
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

    /// Detects document corners directly from an in-memory `DynamicImage` (avoids redundant PNG decoding).
    pub fn detect_quad_from_image(&self, img: &DynamicImage) -> AppResult<QuadPoints> {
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
        let blurred = gaussian_blur_f32(&proxy_luma, 1.1);
        let edges = canny(&blurred, 4.0, 14.0);
        let gx = horizontal_sobel(&blurred);
        let gy = vertical_sobel(&blurred);

        let closed_luma = Self::morph_close_gray(&proxy_luma, 2);

        // Paper whiteness map suppresses warm yellow/brown desk tones alongside dark backgrounds.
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

        let mut best_candidate = Self::extract_quad_via_radon(&proxy_luma, &gx, &gy, &edges);

        let mut masks = [
            build_mask(&closed_whiteness, t_white),
            build_mask(&shadow_lifted, t_lifted),
            build_mask(&closed_luma, t_luma),
        ];

        for mask in &mut masks {
            if let Some(cand) = Self::extract_quad_from_mask(mask, &proxy_luma, &gx, &gy, &edges) {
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

        // Shave a subtle ~1.0% inset on interior-detected edges so dark desk/book-spine fringes vanish cleanly.
        let inset = 0.0105_f32;
        if quad.top_left.x > 0.008 {
            quad.top_left.x = (quad.top_left.x + inset).min(0.45);
        }
        if quad.bottom_left.x > 0.008 {
            quad.bottom_left.x = (quad.bottom_left.x + inset).min(0.45);
        }
        if quad.top_right.x < 0.992 {
            quad.top_right.x = (quad.top_right.x - inset).max(0.55);
        }
        if quad.bottom_right.x < 0.992 {
            quad.bottom_right.x = (quad.bottom_right.x - inset).max(0.55);
        }
        if quad.top_left.y > 0.008 {
            quad.top_left.y = (quad.top_left.y + inset).min(0.45);
        }
        if quad.top_right.y > 0.008 {
            quad.top_right.y = (quad.top_right.y + inset).min(0.45);
        }
        if quad.bottom_left.y < 0.992 {
            quad.bottom_left.y = (quad.bottom_left.y - inset).max(0.55);
        }
        if quad.bottom_right.y < 0.992 {
            quad.bottom_right.y = (quad.bottom_right.y - inset).max(0.55);
        }

        Ok(quad)
    }

    /// Rectifies an in-memory `DynamicImage` using perspective `QuadPoints`.
    pub fn warp_dynamic_image(
        &self,
        img: &DynamicImage,
        quad: &QuadPoints,
    ) -> AppResult<DynamicImage> {
        if Self::is_full_frame_quad(quad) {
            return Ok(img.clone());
        }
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
        Ok(DynamicImage::ImageRgb8(warped))
    }

    fn upscale_for_scan_clarity(img: DynamicImage) -> DynamicImage {
        let (w, h) = img.dimensions();
        let long_edge = w.max(h);
        if !(520..1600).contains(&long_edge) {
            return img;
        }
        let scale = (1900.0_f32 / (long_edge as f32)).clamp(1.0, 2.55);
        let new_w = ((w as f32) * scale).round().max(1.0) as u32;
        let new_h = ((h as f32) * scale).round().max(1.0) as u32;
        if new_w <= w && new_h <= h {
            return img;
        }
        img.resize_exact(new_w, new_h, FilterType::CatmullRom)
    }

    /// Runs warp + rotation + scan filter completely in-memory with zero intermediate PNG encode/decode overhead.
    pub fn enhance_dynamic_image_with_quad(
        &self,
        img: &DynamicImage,
        rotation_deg: u16,
        quad: &QuadPoints,
        filter: FilterPreset,
    ) -> AppResult<DynamicImage> {
        let warped = self.warp_dynamic_image(img, quad)?;
        let rotated = Self::apply_rotation(warped, rotation_deg);
        let prepared = if filter != FilterPreset::Original {
            Self::upscale_for_scan_clarity(rotated)
        } else {
            rotated
        };
        Ok(Self::apply_filter(prepared, filter))
    }
}

impl ImageProcessor for PureRustImageProcessor {
    fn load_validated_image(&self, path: &Path) -> AppResult<Vec<u8>> {
        let decoded = self.decode_validated_image(path)?;
        Self::encode_png(&decoded)
    }

    fn detect_document_quad(&self, image_bytes: &[u8]) -> AppResult<QuadPoints> {
        let img = image::load_from_memory(image_bytes)?;
        self.detect_quad_from_image(&img)
    }

    fn perspective_warp_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>> {
        if Self::is_full_frame_quad(quad) {
            return Ok(image_bytes.to_vec());
        }
        let img = image::load_from_memory(image_bytes)?;
        let warped = self.warp_dynamic_image(&img, quad)?;
        Self::encode_png(&warped)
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
        let img = image::load_from_memory(image_bytes)?;
        let enhanced = self.enhance_dynamic_image_with_quad(&img, rotation_deg, quad, filter)?;
        Self::encode_png(&enhanced)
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

    fn to_preview_data_url(&self, image_bytes: &[u8], max_edge: u32) -> String {
        if let Ok(img) = image::load_from_memory(image_bytes) {
            let (w, h) = img.dimensions();
            let scaled = if w.max(h) > max_edge {
                img.resize(max_edge, max_edge, FilterType::CatmullRom)
            } else {
                img
            };
            let rgb = scaled.to_rgb8();
            let (sw, sh) = rgb.dimensions();
            let mut jpeg = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpeg, 90);
            if enc
                .encode(rgb.as_raw(), sw, sh, ExtendedColorType::Rgb8)
                .is_ok()
            {
                return format!("data:image/jpeg;base64,{}", self.encode_base64(&jpeg));
            }
        }
        self.to_png_data_url(image_bytes)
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

    #[test]
    fn handles_oversized_images_marble_desk_and_clear_format_diagnostics() -> AppResult<()> {
        let proc = PureRustImageProcessor;

        // 1. Oversized camera dimensions (>2600px) downscale crisply without hanging or erroring
        let big = DynamicImage::ImageRgb8(RgbImage::from_pixel(3200, 4200, Rgb([245, 246, 248])));
        let big_png = PureRustImageProcessor::encode_png(&big)?;
        let decoded = PureRustImageProcessor::decode_validated_bytes(&big_png, "big_photo.jpg")?;
        assert!(decoded.dimensions().0.max(decoded.dimensions().1) <= MAX_SCAN_LONG_EDGE);

        // 2. Empty file & disguised HEIC container produce clear diagnostic validation errors
        let empty_err = PureRustImageProcessor::decode_validated_bytes(&[], "empty.jpg")
            .err()
            .ok_or_else(|| AppError::Validation("Expected error for empty image".into()))?;
        assert!(empty_err.to_string().contains("empty"));

        let fake_heic = b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00";
        let heic_err = PureRustImageProcessor::decode_validated_bytes(fake_heic, "renamed.jpg")
            .err()
            .ok_or_else(|| AppError::Validation("Expected error for HEIC container".into()))?;
        assert!(heic_err.to_string().contains("HEIC/HEIF"));

        // 3. Bright patterned marble-like background with dark edge seam around white letter sheet
        let (mw, mh) = (600u32, 800u32);
        let mut marble = RgbImage::new(mw, mh);
        for y in 0..mh {
            for x in 0..mw {
                let vein = (((x as f32 * 0.045 + (y as f32 * 0.03).sin() * 2.5).sin()) * 32.0) as i16;
                let base = (165 + vein).clamp(110, 210) as u8;
                marble.put_pixel(x, y, Rgb([base, base.saturating_sub(4), base.saturating_sub(6)]));
            }
        }
        // Paper region [75..520, 120..735]
        for y in 120..=735 {
            for x in 75..=520 {
                let is_border = y <= 122 || y >= 733 || x <= 77 || x >= 518;
                if is_border {
                    marble.put_pixel(x, y, Rgb([105, 108, 114]));
                } else {
                    marble.put_pixel(x, y, Rgb([218, 220, 224]));
                }
            }
        }
        let quad = proc.detect_quad_from_image(&DynamicImage::ImageRgb8(marble))?;
        assert!(!PureRustImageProcessor::is_full_frame_quad(&quad));
        assert!(quad.top_left.x > 0.08 && quad.top_left.x < 0.20);
        assert!(quad.top_right.x > 0.80 && quad.top_right.x < 0.92);
        assert!(quad.top_left.y > 0.10 && quad.top_left.y < 0.22);
        assert!(quad.bottom_left.y > 0.85 && quad.bottom_left.y < 0.96);

        Ok(())
    }

    #[test]
    fn crops_full_width_notebook_top_bottom_cloth_preserving_header() -> AppResult<()> {
        let (w, h) = (600u32, 894u32);
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let is_cloth = !(44..=832).contains(&y);
                if is_cloth {
                    let stripe = if ((x + y) / 14) % 2 == 0 { 16 } else { 42 };
                    img.put_pixel(x, y, Rgb([stripe, stripe, stripe + 4]));
                } else {
                    // White paper extending edge-to-edge horizontally (`x = 0..600`), with
                    // header text band around y=62..78 and vertical margin rule at x=45 (`0.075`).
                    let is_margin_rule = x == 45 && y > 85 && y < 820;
                    let is_header_ink =
                        (58..=76).contains(&y) && (18..=110).contains(&x) && (x % 5 < 3);
                    let is_header_rule = y == 86 && x > 12 && x < 588;
                    if is_margin_rule || is_header_ink || is_header_rule {
                        img.put_pixel(x, y, Rgb([45, 50, 60]));
                    } else {
                        img.put_pixel(x, y, Rgb([190, 194, 200]));
                    }
                }
            }
        }

        let proc = PureRustImageProcessor;
        let quad = proc.detect_quad_from_image(&DynamicImage::ImageRgb8(img))?;
        assert!(quad.top_left.y > 0.03 && quad.top_left.y < 0.075);
        assert!(quad.bottom_left.y > 0.90 && quad.bottom_left.y < 0.96);
        assert!(quad.top_left.x < 0.03);
        assert!(quad.top_right.x > 0.96);
        Ok(())
    }
}
