//! Resolution-aware CamScanner-grade document enhancement pipeline:
//! fine horizontal deskew, BT.601 luminance conversion, edge-preserving pre-denoising,
//! O(N) replicate-border morphological background normalization, adaptive S-curve levels,
//! 8-connected isolated speckle cleanup, subtle hole-preserving ink strengthening, and debug stage export.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use image::codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder};
use image::{DynamicImage, ExtendedColorType, GrayImage, ImageEncoder, Luma, Rgb, RgbImage};
use imageproc::geometric_transformations::{warp_into, Interpolation, Projection};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::FilterPreset;

/// Built-in enhancement style presets modeled after CamScanner document modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ScanPreset {
    /// Crisp 8-bit anti-aliased grayscale with spotless `#FFFFFF` paper & rich dark ink/lines.
    #[default]
    CamScannerCrisp,
    /// Smooth natural 8-bit grayscale preserving lighter shading & halftone detail.
    BalancedGrayscale,
    /// High-contrast `#FFFFFF` paper preserving blue/red pen accents, stamps & highlights.
    MagicColor,
}

/// Tunable configuration controlling every stage of document scan cleanup & enhancement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanEnhanceConfig {
    pub preset: ScanPreset,
    /// Morphological closing kernel size ratio relative to long image edge (`0.03..=0.05`).
    pub bg_kernel_ratio: f32,
    /// Smooth separable box-blur kernel ratio relative to long edge after morphological closing.
    pub bg_blur_ratio: f32,
    /// Weight (`0.0..=1.0`) blending histogram-estimated paper floor with `white_point`.
    pub adaptive_white_percentile: f32,
    /// Normalized intensity (`0..=255`) clipped strictly to pure `#FFFFFF` (`255`).
    pub white_point: f32,
    /// Normalized intensity (`0..=255`) crushed cleanly to deep black (`0`).
    pub black_point: f32,
    /// Power gamma (`> 1.0` shifts midtone ink & thin ruled lines darker).
    pub midtone_gamma: f32,
    /// Smoothstep S-curve blend `[0.0..=1.0]` for velvety anti-aliased edges.
    pub midtone_bias: f32,
    /// Edge-preserving bilateral pre-denoise blend (`0.0..=1.0`).
    pub denoise_strength: f32,
    /// Maximum 8-connected dark component pixel area removed when isolated from strokes.
    pub speckle_max_area: usize,
    /// Luminance threshold (`0..=255`) separating ink/speckle candidates from paper.
    pub speckle_dark_threshold: u8,
    /// Controlled unsharp mask amount (`>= 0.0`).
    pub sharpen_amount: f32,
    /// Subtle hole-safe fractional soft erosion / ink strengthening (`0.0..=1.0`).
    pub ink_darken_strength: f32,
    /// Outer margin width (`px` at ~1900px scale) cleaned of border-attached shadow strips.
    pub border_clean_px: usize,
    /// Minimum white safety margin (`px` at ~1900px scale) guarded around edge-hugging content.
    pub safety_margin_px: usize,
    /// Maximum fine residual horizontal-line deskew correction in degrees (`0.0` disables).
    pub deskew_max_deg: f32,
    /// High-quality JPEG compression level (`>= 92` recommended for text clarity).
    pub jpeg_quality: u8,
    /// Optional directory where intermediate stage images (`01_warped.png`..`06_final.png`) are written.
    pub debug_output_dir: Option<PathBuf>,
}

impl Default for ScanEnhanceConfig {
    fn default() -> Self {
        Self::cam_scanner_crisp()
    }
}

impl ScanEnhanceConfig {
    /// Default **CamScanner Crisp Grayscale** profile: pure white paper, solid ruled lines, open loops.
    pub fn cam_scanner_crisp() -> Self {
        Self {
            preset: ScanPreset::CamScannerCrisp,
            bg_kernel_ratio: 0.024,
            bg_blur_ratio: 0.013,
            adaptive_white_percentile: 0.70,
            white_point: 223.0,
            black_point: 114.0,
            midtone_gamma: 2.15,
            midtone_bias: 0.30,
            denoise_strength: 0.65,
            speckle_max_area: 5,
            speckle_dark_threshold: 222,
            sharpen_amount: 0.40,
            ink_darken_strength: 0.32,
            border_clean_px: 7,
            safety_margin_px: 16,
            deskew_max_deg: 2.5,
            jpeg_quality: 94,
            debug_output_dir: None,
        }
    }

    /// Natural smooth grayscale keeping nuanced pen pressure and subtle gray shading intact.
    pub fn balanced_grayscale() -> Self {
        Self {
            preset: ScanPreset::BalancedGrayscale,
            bg_kernel_ratio: 0.024,
            bg_blur_ratio: 0.013,
            adaptive_white_percentile: 0.60,
            white_point: 227.0,
            black_point: 72.0,
            midtone_gamma: 1.52,
            midtone_bias: 0.20,
            denoise_strength: 0.55,
            speckle_max_area: 4,
            speckle_dark_threshold: 215,
            sharpen_amount: 0.25,
            ink_darken_strength: 0.14,
            border_clean_px: 6,
            safety_margin_px: 12,
            deskew_max_deg: 2.5,
            jpeg_quality: 94,
            debug_output_dir: None,
        }
    }

    /// High-contrast CamScanner color document profile preserving colored ink & stamps on `#FFFFFF` paper.
    pub fn magic_color() -> Self {
        Self {
            preset: ScanPreset::MagicColor,
            bg_kernel_ratio: 0.024,
            bg_blur_ratio: 0.013,
            adaptive_white_percentile: 0.70,
            white_point: 222.0,
            black_point: 108.0,
            midtone_gamma: 2.05,
            midtone_bias: 0.28,
            denoise_strength: 0.60,
            speckle_max_area: 5,
            speckle_dark_threshold: 220,
            sharpen_amount: 0.38,
            ink_darken_strength: 0.28,
            border_clean_px: 7,
            safety_margin_px: 16,
            deskew_max_deg: 2.5,
            jpeg_quality: 94,
            debug_output_dir: None,
        }
    }

    /// Finishing profile paired cleanly after neural `AiMagicPro` (`DocShadow` + `SPAN 2x`) restoration.
    pub fn magic_pro_finish() -> Self {
        Self {
            preset: ScanPreset::CamScannerCrisp,
            bg_kernel_ratio: 0.022,
            bg_blur_ratio: 0.012,
            adaptive_white_percentile: 0.72,
            white_point: 218.0,
            black_point: 112.0,
            midtone_gamma: 2.05,
            midtone_bias: 0.30,
            denoise_strength: 0.32,
            speckle_max_area: 4,
            speckle_dark_threshold: 222,
            sharpen_amount: 0.25,
            ink_darken_strength: 0.24,
            border_clean_px: 6,
            safety_margin_px: 16,
            deskew_max_deg: 2.0,
            jpeg_quality: 94,
            debug_output_dir: None,
        }
    }

    /// Instantiates a preset config directly from `ScanPreset`.
    pub fn from_preset(preset: ScanPreset) -> Self {
        match preset {
            ScanPreset::CamScannerCrisp => Self::cam_scanner_crisp(),
            ScanPreset::BalancedGrayscale => Self::balanced_grayscale(),
            ScanPreset::MagicColor => Self::magic_color(),
        }
    }

    /// Maps application UI `FilterPreset` to the matching `ScanEnhanceConfig` profile.
    pub fn from_filter_preset(filter: FilterPreset) -> Self {
        let mut cfg = match filter {
            FilterPreset::CamScannerCrisp => Self::cam_scanner_crisp(),
            FilterPreset::AiMagicPro => Self::magic_pro_finish(),
            FilterPreset::Grayscale => Self::balanced_grayscale(),
            FilterPreset::AutoEnhance => {
                let mut c = Self::magic_color();
                c.white_point = 224.0;
                c.black_point = 82.0;
                c.midtone_gamma = 1.62;
                c.ink_darken_strength = 0.16;
                c.sharpen_amount = 0.28;
                c
            }
            FilterPreset::BlackAndWhite => {
                let mut c = Self::cam_scanner_crisp();
                c.white_point = 222.0;
                c.black_point = 122.0;
                c.midtone_gamma = 2.35;
                c.midtone_bias = 0.40;
                c.ink_darken_strength = 0.38;
                c
            }
            FilterPreset::MagicColor | FilterPreset::Original => Self::magic_color(),
        };
        if let Some(dir) = std::env::var_os("PINDAIN_SCAN_DEBUG_DIR") {
            let trimmed = PathBuf::from(dir);
            if !trimmed.as_os_str().is_empty() {
                cfg.debug_output_dir = Some(trimmed);
            }
        }
        cfg
    }
}

/// Executes the full multi-stage enhancement pipeline (`a.fine deskew` -> `b`..`g`) on a cropped/rotated image.
pub fn enhance_scan_with_config(img: DynamicImage, cfg: &ScanEnhanceConfig) -> DynamicImage {
    let rgb = img.to_rgb8();
    let (orig_w, orig_h) = rgb.dimensions();
    if orig_w < 2 || orig_h < 2 {
        return img;
    }

    // Stage (a) Fine projection-profile deskew so tilted horizontal lines level cleanly.
    let deskewed_rgb = if cfg.deskew_max_deg > 0.05 && orig_w.max(orig_h) >= 400 {
        let angle_deg = estimate_fine_skew_deg(&rgb, cfg.deskew_max_deg);
        if angle_deg.abs() >= 0.25 {
            rotate_rgb_white_bg(&rgb, -angle_deg)
        } else {
            rgb
        }
    } else {
        rgb
    };
    save_debug_rgb(cfg.debug_output_dir.as_deref(), "01_warped.png", &deskewed_rgb);

    let (w_u, h_u) = deskewed_rgb.dimensions();
    let w = w_u as usize;
    let h = h_u as usize;

    // Stage (b) ITU-R BT.601 grayscale conversion.
    let gray_u8 = rgb_to_bt601_luma(deskewed_rgb.as_raw(), w, h);

    // Stage (c) Edge-preserving bilateral pre-denoising before contrast boost.
    let denoised_u8 = bilateral_denoise_3x3(&gray_u8, w, h, cfg.denoise_strength);
    save_debug_gray(cfg.debug_output_dir.as_deref(), "02_denoised.png", w_u, h_u, &denoised_u8);

    // Stage (d) Resolution-aware replicate-border morphological closing + double separable box blur.
    let max_dim = w.max(h);
    let close_k = resolution_odd_kernel(max_dim, cfg.bg_kernel_ratio, 41, 91, 9);
    let blur_k = resolution_odd_kernel(max_dim, cfg.bg_blur_ratio, 19, 61, 5);
    let bg_u8 = estimate_illumination_bg_replicate(&denoised_u8, w, h, close_k / 2, blur_k / 2);
    save_debug_gray(cfg.debug_output_dir.as_deref(), "03_background.png", w_u, h_u, &bg_u8);

    let (norm_f, norm_u8) = divide_normalize(&denoised_u8, &bg_u8);
    save_debug_gray(cfg.debug_output_dir.as_deref(), "04_normalized.png", w_u, h_u, &norm_u8);

    // Stage (e) Adaptive white-point + black-point + smooth S-curve/gamma mapping (anti-aliased 8-bit).
    let eff_white = compute_adaptive_white_point(&norm_u8, cfg.white_point, cfg.adaptive_white_percentile);
    let mut leveled = apply_levels_scurve(
        &norm_f,
        cfg.black_point,
        eff_white,
        cfg.midtone_gamma,
        cfg.midtone_bias,
    );
    save_debug_gray(cfg.debug_output_dir.as_deref(), "05_levels.png", w_u, h_u, &leveled);

    // Stage (f) Outer border strip cleaning & 8-connectivity isolated speckle removal.
    let scale_factor = (max_dim as f32) / 1900.0;
    let eff_border_px = if max_dim >= 300 && cfg.border_clean_px > 0 {
        ((cfg.border_clean_px as f32) * scale_factor.clamp(0.45, 1.25))
            .round()
            .max(2.0) as usize
    } else {
        0
    };
    if eff_border_px > 0 {
        clean_border_noise_strips(&mut leveled, w, h, eff_border_px, cfg.speckle_dark_threshold);
    }

    let eff_speckle_area = if cfg.speckle_max_area > 0 && max_dim >= 200 {
        let scaled = ((cfg.speckle_max_area as f32) * (scale_factor * scale_factor).clamp(0.25, 1.2))
            .round()
            .max(1.0) as usize;
        scaled.min(cfg.speckle_max_area.max(1))
    } else {
        0
    };
    if eff_speckle_area > 0 {
        remove_isolated_speckles(&mut leveled, w, h, eff_speckle_area, cfg.speckle_dark_threshold);
    }

    // Stage (g) Hole-safe subtle ink strengthening + controlled unsharp mask.
    let strengthened = strengthen_ink_strokes(
        &leveled,
        w,
        h,
        cfg.ink_darken_strength,
        cfg.sharpen_amount,
    );

    if cfg.preset == ScanPreset::MagicColor {
        let mut color_out = reconstruct_magic_color(&deskewed_rgb, &gray_u8, &bg_u8, &strengthened, w, h);
        if cfg.safety_margin_px > 0 && max_dim >= 800 {
            let eff_margin = ((cfg.safety_margin_px as f32) * scale_factor.clamp(0.5, 1.2)).round() as usize;
            color_out = apply_safety_margin_rgb(&color_out, eff_margin, 210);
        }
        save_debug_rgb(cfg.debug_output_dir.as_deref(), "06_final.png", &color_out);
        DynamicImage::ImageRgb8(color_out)
    } else {
        let mut gray_img = GrayImage::from_raw(w_u, h_u, strengthened)
            .unwrap_or_else(|| GrayImage::new(w_u, h_u));
        if cfg.safety_margin_px > 0 && max_dim >= 800 {
            let eff_margin = ((cfg.safety_margin_px as f32) * scale_factor.clamp(0.5, 1.2)).round() as usize;
            gray_img = apply_safety_margin_gray(&gray_img, eff_margin, 210);
        }
        save_debug_gray(
            cfg.debug_output_dir.as_deref(),
            "06_final.png",
            gray_img.width(),
            gray_img.height(),
            gray_img.as_raw(),
        );
        DynamicImage::ImageLuma8(gray_img)
    }
}

/// Maps `0..=255` normalized luma cleanly with white-point clip, black-point crush, and smooth gamma curve.
pub fn map_levels_value(
    norm_val: f32,
    black_point: f32,
    white_point: f32,
    midtone_gamma: f32,
    midtone_bias: f32,
) -> u8 {
    let wp = white_point.clamp(24.0, 255.0);
    let bp = black_point.clamp(0.0, (wp - 8.0).max(0.0));
    if norm_val >= wp {
        return 255;
    }
    if norm_val <= bp {
        return 0;
    }
    let t = ((norm_val - bp) / (wp - bp)).clamp(0.0, 1.0);
    let gamma = midtone_gamma.clamp(0.2, 5.0);
    let bias = midtone_bias.clamp(0.0, 1.0);
    let t_gamma = t.powf(gamma);
    let t_smooth = t_gamma * t_gamma * (3.0 - 2.0 * t_gamma);
    let curved = t_gamma * (1.0 - bias) + t_smooth * bias;
    (curved * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Normalizes a single luma sample by its local background estimate: `clamp((gray / max(bg, 1.0)) * 255.0, 0, 255)`.
#[inline]
pub fn normalize_by_background(gray: u8, bg: u8) -> f32 {
    let g = f32::from(gray);
    let b = f32::from(bg).max(1.0);
    ((g / b) * 255.0).clamp(0.0, 255.0)
}

/// Computes an odd resolution-scaled kernel size clamped cleanly for high-resolution vs small images.
pub fn resolution_odd_kernel(
    long_edge: usize,
    ratio: f32,
    hi_min: usize,
    hi_max: usize,
    lo_min: usize,
) -> usize {
    let raw = ((long_edge as f32) * ratio).round() as usize;
    let clamped = if long_edge >= 1000 {
        raw.clamp(hi_min, hi_max)
    } else {
        raw.clamp(lo_min, long_edge.max(lo_min))
    };
    clamped | 1
}

fn rgb_to_bt601_luma(raw: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    out.par_iter_mut().enumerate().for_each(|(i, slot)| {
        let idx = i * 3;
        let y = 0.299 * f32::from(raw[idx])
            + 0.587 * f32::from(raw[idx + 1])
            + 0.114 * f32::from(raw[idx + 2]);
        *slot = y.round().clamp(0.0, 255.0) as u8;
    });
    out
}

fn bilateral_denoise_3x3(gray: &[u8], w: usize, h: usize, strength: f32) -> Vec<u8> {
    let blend = strength.clamp(0.0, 1.0);
    if blend <= 0.01 || w < 2 || h < 2 {
        return gray.to_vec();
    }
    let sigma_r = 24.0 + (1.0 - blend) * 12.0;
    let denom = 2.0 * sigma_r * sigma_r;
    let mut range_lut = [0.0_f32; 256];
    for (diff, slot) in range_lut.iter_mut().enumerate() {
        let d = diff as f32;
        *slot = (-(d * d) / denom).exp();
    }

    let mut out = vec![0u8; w * h];
    let w_i = w as isize;
    let h_i = h as isize;
    let spatial = [[1.0_f32, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0]];

    out.par_chunks_mut(w).enumerate().for_each(|(y, row_out)| {
        let yi = y as isize;
        for (x, slot) in row_out.iter_mut().enumerate() {
            let xi = x as isize;
            let center = gray[y * w + x];
            let mut sum_w = 0.0_f32;
            let mut sum_v = 0.0_f32;
            for dy in -1_isize..=1 {
                let sy = (yi + dy).clamp(0, h_i - 1) as usize;
                let row_off = sy * w;
                let sw_row = &spatial[(dy + 1) as usize];
                for dx in -1_isize..=1 {
                    let sx = (xi + dx).clamp(0, w_i - 1) as usize;
                    let nb = gray[row_off + sx];
                    let diff = center.abs_diff(nb) as usize;
                    let weight = sw_row[(dx + 1) as usize] * range_lut[diff];
                    sum_w += weight;
                    sum_v += weight * f32::from(nb);
                }
            }
            let filtered = if sum_w > 1e-6 { sum_v / sum_w } else { f32::from(center) };
            let mixed = f32::from(center) * (1.0 - blend) + filtered * blend;
            *slot = mixed.round().clamp(0.0, 255.0) as u8;
        }
    });
    out
}

/// 1D monotonic deque sliding extremum with explicit replicate border extension of `radius` samples.
fn sliding_extremum_1d_replicate(src: &[u8], radius: usize, find_max: bool, scratch: &mut Vec<u8>) -> Vec<u8> {
    let len = src.len();
    if len == 0 || radius == 0 {
        return src.to_vec();
    }
    let ext_len = len + radius * 2;
    scratch.clear();
    scratch.reserve(ext_len);
    let first = src[0];
    let last = src[len - 1];
    scratch.resize(radius, first);
    scratch.extend_from_slice(src);
    scratch.resize(ext_len, last);

    let mut out = vec![0u8; len];
    let mut dq: VecDeque<(usize, u8)> = VecDeque::with_capacity(radius * 2 + 2);
    let win = radius * 2 + 1;

    for (idx, &val) in scratch.iter().enumerate() {
        while let Some(&(_, back_v)) = dq.back() {
            if (find_max && back_v <= val) || (!find_max && back_v >= val) {
                dq.pop_back();
            } else {
                break;
            }
        }
        dq.push_back((idx, val));

        if let Some(&(front_idx, _)) = dq.front()
            && idx >= win
            && front_idx <= idx - win
        {
            dq.pop_front();
        }
        if idx + 1 >= win {
            let out_idx = idx + 1 - win;
            if out_idx < len {
                out[out_idx] = dq.front().map(|&(_, v)| v).unwrap_or(src[out_idx]);
            }
        }
    }
    out
}

/// Separable O(N) morphological extremum with replicate boundaries on rows and columns.
pub fn morph_filter_replicate(plane: &[u8], w: usize, h: usize, radius: usize, find_max: bool) -> Vec<u8> {
    if w == 0 || h == 0 || radius == 0 {
        return plane.to_vec();
    }
    let mut horiz = vec![0u8; w * h];
    horiz
        .par_chunks_mut(w)
        .enumerate()
        .for_each_init(Vec::new, |scratch, (y, dst_row)| {
            let src_row = &plane[y * w..(y + 1) * w];
            let res = sliding_extremum_1d_replicate(src_row, radius, find_max, scratch);
            dst_row.copy_from_slice(&res);
        });

    let mut out = vec![0u8; w * h];
    let cols: Vec<Vec<u8>> = (0..w)
        .into_par_iter()
        .map_init(
            || (vec![0u8; h], Vec::new()),
            |(col_buf, scratch), x| {
                for y in 0..h {
                    col_buf[y] = horiz[y * w + x];
                }
                sliding_extremum_1d_replicate(col_buf, radius, find_max, scratch)
            },
        )
        .collect();

    for (x, col) in cols.into_iter().enumerate() {
        for (y, &v) in col.iter().enumerate() {
            out[y * w + x] = v;
        }
    }
    out
}

/// O(N) separable prefix-sum box blur with exact replicate boundary handling.
pub fn box_blur_replicate(plane: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    if w == 0 || h == 0 || radius == 0 {
        return plane.to_vec();
    }
    let r_i = radius as isize;
    let w_i = w as isize;
    let h_i = h as isize;
    let win = (radius * 2 + 1) as u32;

    let mut horiz = vec![0u8; w * h];
    horiz
        .par_chunks_mut(w)
        .enumerate()
        .for_each_init(|| vec![0u32; w + 1], |pref, (y, dst_row)| {
            let row = &plane[y * w..(y + 1) * w];
            pref[0] = 0;
            for (x, &v) in row.iter().enumerate() {
                pref[x + 1] = pref[x] + u32::from(v);
            }
            let first = u32::from(row[0]);
            let last = u32::from(row[w - 1]);
            for (x, slot) in dst_row.iter_mut().enumerate() {
                let xi = x as isize;
                let left_pad = (r_i - xi).max(0) as u32;
                let right_pad = (xi + r_i - (w_i - 1)).max(0) as u32;
                let lo = x.saturating_sub(radius);
                let hi = (x + radius + 1).min(w);
                let sum = left_pad * first + (pref[hi] - pref[lo]) + right_pad * last;
                *slot = (sum / win) as u8;
            }
        });

    let cols: Vec<Vec<u8>> = (0..w)
        .into_par_iter()
        .map_init(|| vec![0u32; h + 1], |pref, x| {
            pref[0] = 0;
            for y in 0..h {
                pref[y + 1] = pref[y] + u32::from(horiz[y * w + x]);
            }
            let first = u32::from(horiz[x]);
            let last = u32::from(horiz[(h - 1) * w + x]);
            let mut col_out = vec![0u8; h];
            for (y, slot) in col_out.iter_mut().enumerate() {
                let yi = y as isize;
                let top_pad = (r_i - yi).max(0) as u32;
                let bot_pad = (yi + r_i - (h_i - 1)).max(0) as u32;
                let lo = y.saturating_sub(radius);
                let hi = (y + radius + 1).min(h);
                let sum = top_pad * first + (pref[hi] - pref[lo]) + bot_pad * last;
                *slot = (sum / win) as u8;
            }
            col_out
        })
        .collect();

    let mut out = vec![0u8; w * h];
    for (x, col) in cols.into_iter().enumerate() {
        for (y, &v) in col.iter().enumerate() {
            out[y * w + x] = v;
        }
    }
    out
}

/// Estimates illumination surface via replicate-border morphological closing + iterated box Gaussian blur.
pub fn estimate_illumination_bg_replicate(
    gray: &[u8],
    w: usize,
    h: usize,
    close_radius: usize,
    blur_radius: usize,
) -> Vec<u8> {
    let dilated = morph_filter_replicate(gray, w, h, close_radius, true);
    let closed = morph_filter_replicate(&dilated, w, h, close_radius, false);
    let r1 = (blur_radius / 2).max(1);
    let pass1 = box_blur_replicate(&closed, w, h, r1);
    box_blur_replicate(&pass1, w, h, r1)
}

fn divide_normalize(denoised: &[u8], bg: &[u8]) -> (Vec<f32>, Vec<u8>) {
    let len = denoised.len();
    let mut norm_f = vec![0.0_f32; len];
    let mut norm_u8 = vec![0u8; len];
    for i in 0..len {
        let nf = normalize_by_background(denoised[i], bg[i]);
        norm_f[i] = nf;
        norm_u8[i] = nf.round().clamp(0.0, 255.0) as u8;
    }
    (norm_f, norm_u8)
}

fn compute_adaptive_white_point(
    norm_u8: &[u8],
    base_white_point: f32,
    adaptive_weight: f32,
) -> f32 {
    if adaptive_weight <= 0.01 || norm_u8.is_empty() {
        return base_white_point;
    }
    let mut hist = [0u64; 256];
    for &v in norm_u8 {
        hist[usize::from(v)] += 1;
    }
    let total = norm_u8.len() as u64;
    let paper_count: u64 = hist[195..=255].iter().sum();
    if paper_count * 100 < total * 35 {
        return base_white_point;
    }
    let low_target = (paper_count * 12) / 100;
    let mut acc = 0u64;
    let mut paper_low = base_white_point;
    for (bin, &c) in hist.iter().enumerate().skip(195) {
        acc += c;
        if acc >= low_target {
            paper_low = (bin as f32) - 4.0;
            break;
        }
    }
    let clamped_est = paper_low.clamp(base_white_point - 3.0, base_white_point + 5.0);
    let w = adaptive_weight.clamp(0.0, 1.0);
    base_white_point * (1.0 - w) + clamped_est * w
}

fn apply_levels_scurve(
    norm_f: &[f32],
    black_point: f32,
    white_point: f32,
    midtone_gamma: f32,
    midtone_bias: f32,
) -> Vec<u8> {
    let mut out = vec![0u8; norm_f.len()];
    out.par_iter_mut().enumerate().for_each(|(i, slot)| {
        *slot = map_levels_value(
            norm_f[i],
            black_point,
            white_point,
            midtone_gamma,
            midtone_bias,
        );
    });
    out
}

/// Clears outer rim & shallow border-anchored dark strips without disturbing long ruled lines or interior text.
fn clean_border_noise_strips(
    img: &mut [u8],
    w: usize,
    h: usize,
    border_px: usize,
    dark_thresh: u8,
) {
    if w < 8 || h < 8 || border_px == 0 {
        return;
    }
    let total = w * h;
    let rim = border_px.min(3);
    for y in 0..h {
        for x in 0..w {
            let dist = x.min(w - 1 - x).min(y).min(h - 1 - y);
            if dist < rim {
                img[y * w + x] = 255;
            }
        }
    }

    // Clear thick spine/cloth shadow streaks hugging outer margins without cutting thin ruled lines or left checkboxes.
    let left_depth = border_px.min(w / 24);
    let right_depth = (border_px * 4).min(w / 12);
    let right_min_v_run = 10usize;
    let left_min_v_run = (border_px * 3).max(24);
    for (is_right, depth, min_run) in [
        (false, left_depth, left_min_v_run),
        (true, right_depth, right_min_v_run),
    ] {
        if depth <= rim {
            continue;
        }
        let x_start = if is_right { w - depth } else { 0 };
        let x_end = if is_right { w } else { depth };
        for x in x_start..x_end {
            let mut y = 0usize;
            while y < h {
                while y < h && img[y * w + x] >= dark_thresh {
                    y += 1;
                }
                let start = y;
                while y < h && img[y * w + x] < dark_thresh {
                    y += 1;
                }
                if y - start >= min_run {
                    for py in start..y {
                        img[py * w + x] = 255;
                    }
                }
            }
        }
    }

    // Top & bottom margin horizontal cloth/shadow streaks inside outer ~11px.
    let tb_depth = (border_px + 4).min(h / 18);
    let min_h_run = (border_px * 3).max(20);
    if tb_depth > rim {
        for &is_bottom in &[false, true] {
            let y_start = if is_bottom { h - tb_depth } else { 0 };
            let y_end = if is_bottom { h } else { tb_depth };
            for y in y_start..y_end {
                let row_off = y * w;
                let mut x = 0usize;
                while x < w {
                    while x < w && img[row_off + x] >= dark_thresh {
                        x += 1;
                    }
                    let start = x;
                    while x < w && img[row_off + x] < dark_thresh {
                        x += 1;
                    }
                    if x - start >= min_h_run {
                        for px in start..x {
                            img[row_off + px] = 255;
                        }
                    }
                }
            }
        }
    }

    let max_depth = (border_px * 3 + 3).min(w / 5).min(h / 5);
    let mut visited = vec![0u8; total];
    let mut queue = Vec::with_capacity(512);
    let mut comp = Vec::with_capacity(512);

    for sy in 0..h {
        for sx in 0..w {
            let dist = sx.min(w - 1 - sx).min(sy).min(h - 1 - sy);
            if dist > border_px {
                continue;
            }
            let s_idx = sy * w + sx;
            if visited[s_idx] != 0 || img[s_idx] >= dark_thresh {
                continue;
            }

            // Identify which frame edge this seed hugs (`top`, `bottom`, `left`, `right`).
            let touches_left = sx <= border_px;
            let touches_right = sx + border_px + 1 >= w;
            let touches_top = sy <= border_px;
            let touches_bottom = sy + border_px + 1 >= h;

            visited[s_idx] = 1;
            queue.clear();
            comp.clear();
            queue.push(s_idx);

            let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx, sx, sy, sy);
            let mut head = 0usize;

            while head < queue.len() {
                let idx = queue[head];
                head += 1;
                comp.push(idx);
                let cx = idx % w;
                let cy = idx / w;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                if comp.len() > (w + h) * max_depth {
                    break;
                }

                for dy in -1_isize..=1 {
                    let ny = cy as isize + dy;
                    if ny < 0 || ny >= h as isize {
                        continue;
                    }
                    let ny_u = ny as usize;
                    for dx in -1_isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = cx as isize + dx;
                        if nx < 0 || nx >= w as isize {
                            continue;
                        }
                        let n_idx = ny_u * w + (nx as usize);
                        if visited[n_idx] == 0 && img[n_idx] < dark_thresh {
                            visited[n_idx] = 1;
                            queue.push(n_idx);
                        }
                    }
                }
            }

            // A component is border noise only when its penetration away from its anchored edge(s)
            // stays within `max_depth` (shallow shadow/cloth band), never deleting full-page lines.
            let shallow_left = touches_left && max_x < max_depth;
            let shallow_right = touches_right && min_x + max_depth >= w;
            let shallow_top = touches_top && max_y < max_depth;
            let shallow_bottom = touches_bottom && min_y + max_depth >= h;
            if shallow_left || shallow_right || shallow_top || shallow_bottom {
                for &p_idx in &comp {
                    img[p_idx] = 255;
                }
            }
        }
    }
}

/// Removes tiny isolated 8-connected dust specks while preserving periods, colons, and `'i'`/`'j'` dots near text.
fn remove_isolated_speckles(
    img: &mut [u8],
    w: usize,
    h: usize,
    max_area: usize,
    dark_thresh: u8,
) {
    if max_area == 0 || w < 4 || h < 4 {
        return;
    }
    let total = w * h;
    let mut visited = vec![0u8; total];
    let mut queue = Vec::with_capacity(max_area * 4);
    let mut comp = Vec::with_capacity(max_area * 2);
    let halo = 6usize;

    for sy in 0..h {
        for sx in 0..w {
            let s_idx = sy * w + sx;
            if visited[s_idx] != 0 || img[s_idx] >= dark_thresh {
                continue;
            }
            visited[s_idx] = 1;
            queue.clear();
            comp.clear();
            queue.push(s_idx);
            let mut head = 0usize;
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx, sx, sy, sy);
            let mut oversized = false;

            while head < queue.len() {
                let idx = queue[head];
                head += 1;
                comp.push(idx);
                let cx = idx % w;
                let cy = idx / w;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                if comp.len() > max_area {
                    oversized = true;
                }
                if comp.len() > max_area + 24 {
                    break;
                }

                for dy in -1_isize..=1 {
                    let ny = cy as isize + dy;
                    if ny < 0 || ny >= h as isize {
                        continue;
                    }
                    let ny_u = ny as usize;
                    for dx in -1_isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = cx as isize + dx;
                        if nx < 0 || nx >= w as isize {
                            continue;
                        }
                        let n_idx = ny_u * w + (nx as usize);
                        if visited[n_idx] == 0 && img[n_idx] < dark_thresh {
                            visited[n_idx] = 1;
                            queue.push(n_idx);
                        }
                    }
                }
            }

            if oversized {
                continue;
            }

            // Protect small punctuation / i-dots sitting close to larger letters or lines.
            let x0 = min_x.saturating_sub(halo);
            let x1 = (max_x + halo).min(w - 1);
            let y0 = min_y.saturating_sub(halo);
            let y1 = (max_y + halo).min(h - 1);
            let mut near_stroke = false;
            'halo_scan: for py in y0..=y1 {
                for px in x0..=x1 {
                    let p_idx = py * w + px;
                    if img[p_idx] < dark_thresh && !comp.contains(&p_idx) {
                        near_stroke = true;
                        break 'halo_scan;
                    }
                }
            }
            if !near_stroke {
                for &p_idx in &comp {
                    img[p_idx] = 255;
                }
            }
        }
    }
}

/// Applies hole-safe fractional cross-erosion darkening and controlled unsharp mask finishing.
fn strengthen_ink_strokes(
    src: &[u8],
    w: usize,
    h: usize,
    ink_darken_strength: f32,
    sharpen_amount: f32,
) -> Vec<u8> {
    if w < 3 || h < 3 {
        return src.to_vec();
    }
    let darken = ink_darken_strength.clamp(0.0, 1.0);
    let sharp = sharpen_amount.clamp(0.0, 2.0);

    let eroded = if darken > 0.01 {
        let mut buf = vec![0u8; w * h];
        buf.par_chunks_mut(w).enumerate().for_each(|(y, dst_row)| {
            let ym1 = y.saturating_sub(1);
            let yp1 = (y + 1).min(h - 1);
            for (x, slot) in dst_row.iter_mut().enumerate() {
                let xm1 = x.saturating_sub(1);
                let xp1 = (x + 1).min(w - 1);
                let c = src[y * w + x];
                let up = src[ym1 * w + x];
                let dn = src[yp1 * w + x];
                let lf = src[y * w + xm1];
                let rt = src[y * w + xp1];
                let cross_min = c.min(up).min(dn).min(lf).min(rt);

                if cross_min >= c {
                    *slot = c;
                    continue;
                }

                // Protect enclosed bright interiors inside small loops ('a', 'e', 'o', 'g').
                let dark_cross_walls = [up, dn, lf, rt].into_iter().filter(|&v| v < 185).count();
                let weight = if c < 228 {
                    darken
                } else if dark_cross_walls <= 2 && cross_min < 155 {
                    darken * 0.28
                } else {
                    0.0
                };
                let val = f32::from(c) * (1.0 - weight) + f32::from(cross_min) * weight;
                *slot = val.round().clamp(0.0, 255.0) as u8;
            }
        });
        buf
    } else {
        src.to_vec()
    };

    if sharp <= 0.01 {
        return eroded;
    }

    let mut out = vec![0u8; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, dst_row)| {
        let ym1 = y.saturating_sub(1);
        let yp1 = (y + 1).min(h - 1);
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(w - 1);
            let center = eroded[y * w + x];
            if center >= 252 {
                *slot = 255;
                continue;
            }
            let blur = (f32::from(eroded[ym1 * w + xm1])
                + 2.0 * f32::from(eroded[ym1 * w + x])
                + f32::from(eroded[ym1 * w + xp1])
                + 2.0 * f32::from(eroded[y * w + xm1])
                + 4.0 * f32::from(center)
                + 2.0 * f32::from(eroded[y * w + xp1])
                + f32::from(eroded[yp1 * w + xm1])
                + 2.0 * f32::from(eroded[yp1 * w + x])
                + f32::from(eroded[yp1 * w + xp1]))
                / 16.0;
            let s = f32::from(center) + sharp * (f32::from(center) - blur);
            *slot = s.round().clamp(0.0, 255.0) as u8;
        }
    });
    out
}

fn reconstruct_magic_color(
    rgb: &RgbImage,
    orig_gray: &[u8],
    bg: &[u8],
    final_gray: &[u8],
    w: usize,
    h: usize,
) -> RgbImage {
    let raw = rgb.as_raw();
    let mut out = vec![255u8; w * h * 3];
    out.par_chunks_mut(w * 3).enumerate().for_each(|(y, dst_row)| {
        for x in 0..w {
            let i = y * w + x;
            let idx = i * 3;
            let ty = f32::from(final_gray[i]);
            if ty >= 252.0 {
                dst_row[x * 3] = 255;
                dst_row[x * 3 + 1] = 255;
                dst_row[x * 3 + 2] = 255;
                continue;
            }
            let bg_v = f32::from(bg[i]).max(1.0);
            let nr = (f32::from(raw[idx]) * 255.0 / bg_v).clamp(0.0, 255.0);
            let ng = (f32::from(raw[idx + 1]) * 255.0 / bg_v).clamp(0.0, 255.0);
            let nb = (f32::from(raw[idx + 2]) * 255.0 / bg_v).clamp(0.0, 255.0);
            let ny = (f32::from(orig_gray[i]) * 255.0 / bg_v).clamp(0.0, 255.0);
            let sat = 1.25 * (1.0 - ty / 255.0).clamp(0.0, 1.0);
            dst_row[x * 3] = (ty + (nr - ny) * sat).round().clamp(0.0, 255.0) as u8;
            dst_row[x * 3 + 1] = (ty + (ng - ny) * sat).round().clamp(0.0, 255.0) as u8;
            dst_row[x * 3 + 2] = (ty + (nb - ny) * sat).round().clamp(0.0, 255.0) as u8;
        }
    });
    RgbImage::from_raw(w as u32, h as u32, out).unwrap_or_else(|| rgb.clone())
}

/// Estimates fine page tilt (`[-max_deg, +max_deg]`) by maximizing horizontal row-projection energy.
fn estimate_fine_skew_deg(rgb: &RgbImage, max_deg: f32) -> f32 {
    let (w, h) = rgb.dimensions();
    let max_side = w.max(h);
    let scale = (320.0 / (max_side as f32)).min(1.0);
    let pw = ((w as f32) * scale).round().max(32.0) as usize;
    let ph = ((h as f32) * scale).round().max(32.0) as usize;

    let raw = rgb.as_raw();
    let wu = w as usize;
    let mut proxy = vec![0.0_f32; pw * ph];
    for py in 0..ph {
        let sy = ((py as f32) * (h as f32 - 1.0) / ((ph - 1) as f32)).round() as usize;
        for px in 0..pw {
            let sx = ((px as f32) * (w as f32 - 1.0) / ((pw - 1) as f32)).round() as usize;
            let idx = (sy * wu + sx) * 3;
            let luma = 0.299 * f32::from(raw[idx])
                + 0.587 * f32::from(raw[idx + 1])
                + 0.114 * f32::from(raw[idx + 2]);
            proxy[py * pw + px] = luma;
        }
    }

    let x0 = pw / 10;
    let x1 = (pw * 9) / 10;
    let y0 = ph / 10;
    let y1 = (ph * 9) / 10;
    let cx = (pw as f32) * 0.5;
    let cy = (ph as f32) * 0.5;

    // Emphasize thin horizontal edges (ruled lines + text horizontal strokes).
    let mut edge_weight = vec![0.0_f32; pw * ph];
    for y in 1..ph - 1 {
        for x in x0..x1 {
            let dv = (proxy[(y + 1) * pw + x] - proxy[(y - 1) * pw + x]).abs();
            let dark = (205.0 - proxy[y * pw + x]).max(0.0);
            edge_weight[y * pw + x] = (dv * 0.7 + dark * 0.5).clamp(0.0, 255.0);
        }
    }

    let score_angle = |deg: f32| -> f64 {
        let sin_a = deg.to_radians().sin();
        let mut bins = vec![0.0_f64; ph];
        for y in y0..y1 {
            let row_off = y * pw;
            let dy = (y as f32) - cy;
            for x in x0..x1 {
                let w_px = edge_weight[row_off + x];
                if w_px <= 12.0 {
                    continue;
                }
                let rx = (x as f32) - cx;
                let ry = (cy + dy + rx * sin_a).round() as isize;
                if ry >= 0 && ry < (ph as isize) {
                    bins[ry as usize] += f64::from(w_px);
                }
            }
        }
        bins.iter().map(|&v| v * v).sum()
    };

    let zero_score = score_angle(0.0);
    let mut best_deg = 0.0_f32;
    let mut best_score = zero_score;
    let step = 0.15_f32;
    let steps = (max_deg / step).round() as isize;
    for k in -steps..=steps {
        if k == 0 {
            continue;
        }
        let deg = (k as f32) * step;
        let sc = score_angle(deg);
        if sc > best_score {
            best_score = sc;
            best_deg = deg;
        }
    }

    if best_score > zero_score * 1.035 {
        best_deg
    } else {
        0.0
    }
}

fn rotate_rgb_white_bg(rgb: &RgbImage, deg: f32) -> RgbImage {
    let (w, h) = rgb.dimensions();
    let cx = (w as f32) * 0.5;
    let cy = (h as f32) * 0.5;
    let proj = Projection::translate(cx, cy)
        * Projection::rotate(deg.to_radians())
        * Projection::translate(-cx, -cy);
    let mut out = ImageBuffer_white_rgb(w, h);
    warp_into(
        rgb,
        &proj,
        Interpolation::Bicubic,
        Rgb([255u8, 255u8, 255u8]),
        &mut out,
    );
    out
}

#[allow(non_snake_case)]
fn ImageBuffer_white_rgb(w: u32, h: u32) -> RgbImage {
    RgbImage::from_pixel(w, h, Rgb([255u8, 255u8, 255u8]))
}

/// Guards tight outer margins if page strokes/checkboxes sit closer than `safety_px` without cutting anything.
fn apply_safety_margin_gray(img: &GrayImage, safety_px: usize, ink_thresh: u8) -> GrayImage {
    let (w_u, h_u) = img.dimensions();
    let w = w_u as usize;
    let h = h_u as usize;
    if safety_px == 0 || w < safety_px * 3 || h < safety_px * 3 {
        return img.clone();
    }
    let pads = compute_side_safety_pads(w, h, safety_px, |x, y| img.get_pixel(x as u32, y as u32).0[0] < ink_thresh);
    if pads == [0, 0, 0, 0] {
        return img.clone();
    }
    let nw = w + pads[0] + pads[1];
    let nh = h + pads[2] + pads[3];
    let mut out = GrayImage::from_pixel(nw as u32, nh as u32, Luma([255u8]));
    let src = img.as_raw();
    let dst = out.as_mut();
    for y in 0..h {
        let src_off = y * w;
        let dst_off = (y + pads[2]) * nw + pads[0];
        dst[dst_off..dst_off + w].copy_from_slice(&src[src_off..src_off + w]);
    }
    out
}

fn apply_safety_margin_rgb(img: &RgbImage, safety_px: usize, ink_thresh: u8) -> RgbImage {
    let (w_u, h_u) = img.dimensions();
    let w = w_u as usize;
    let h = h_u as usize;
    if safety_px == 0 || w < safety_px * 3 || h < safety_px * 3 {
        return img.clone();
    }
    let pads = compute_side_safety_pads(w, h, safety_px, |x, y| {
        let px = img.get_pixel(x as u32, y as u32).0;
        let luma = (u16::from(px[0]) * 30 + u16::from(px[1]) * 59 + u16::from(px[2]) * 11) / 100;
        luma < u16::from(ink_thresh)
    });
    if pads == [0, 0, 0, 0] {
        return img.clone();
    }
    let nw = w + pads[0] + pads[1];
    let nh = h + pads[2] + pads[3];
    let mut out = RgbImage::from_pixel(nw as u32, nh as u32, Rgb([255u8, 255u8, 255u8]));
    let src = img.as_raw();
    let dst = out.as_mut();
    for y in 0..h {
        let src_off = y * w * 3;
        let dst_off = ((y + pads[2]) * nw + pads[0]) * 3;
        dst[dst_off..dst_off + w * 3].copy_from_slice(&src[src_off..src_off + w * 3]);
    }
    out
}

/// Computes `[left_pad, right_pad, top_pad, bottom_pad]` when dense ink touches `< safety_px` from an edge.
fn compute_side_safety_pads<F>(w: usize, h: usize, safety_px: usize, is_dark: F) -> [usize; 4]
where
    F: Fn(usize, usize) -> bool,
{
    let min_ink_hits = (safety_px / 2).max(16);
    let mut left_nearest = safety_px;
    let mut left_hits = 0usize;
    for y in (h / 12)..((h * 11) / 12) {
        for x in 2..safety_px {
            if is_dark(x, y) {
                left_hits += 1;
                left_nearest = left_nearest.min(x);
                break;
            }
        }
    }
    let left_pad = if left_hits >= min_ink_hits && left_nearest < safety_px {
        safety_px - left_nearest
    } else {
        0
    };

    let mut top_nearest = safety_px;
    let mut top_hits = 0usize;
    for x in (w / 12)..((w * 11) / 12) {
        for y in 2..safety_px {
            if is_dark(x, y) {
                top_hits += 1;
                top_nearest = top_nearest.min(y);
                break;
            }
        }
    }
    let top_pad = if top_hits >= min_ink_hits && top_nearest < safety_px {
        safety_px - top_nearest
    } else {
        0
    };

    [left_pad, 0, top_pad, 0]
}

fn save_debug_gray(dir: Option<&Path>, file_name: &str, w: u32, h: u32, buf: &[u8]) {
    let Some(base) = dir else {
        return;
    };
    if std::fs::create_dir_all(base).is_err() {
        return;
    }
    let out_path = base.join(file_name);
    if let Ok(file) = std::fs::File::create(out_path) {
        let enc = PngEncoder::new_with_quality(file, CompressionType::Fast, PngFilterType::Sub);
        let _ = enc.write_image(buf, w, h, ExtendedColorType::L8);
    }
}

fn save_debug_rgb(dir: Option<&Path>, file_name: &str, rgb: &RgbImage) {
    let Some(base) = dir else {
        return;
    };
    if std::fs::create_dir_all(base).is_err() {
        return;
    }
    let out_path = base.join(file_name);
    if let Ok(file) = std::fs::File::create(out_path) {
        let enc = PngEncoder::new_with_quality(file, CompressionType::Fast, PngFilterType::Sub);
        let _ = enc.write_image(rgb.as_raw(), rgb.width(), rgb.height(), ExtendedColorType::Rgb8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_curve_clips_paper_crushes_black_and_darkens_midtones() {
        let wp = 220.0;
        let bp = 112.0;
        assert_eq!(map_levels_value(255.0, bp, wp, 2.05, 0.30), 255);
        assert_eq!(map_levels_value(220.0, bp, wp, 2.05, 0.30), 255);
        assert_eq!(map_levels_value(112.0, bp, wp, 2.05, 0.30), 0);
        assert_eq!(map_levels_value(40.0, bp, wp, 2.05, 0.30), 0);

        // Mid-point normalized ink (166.0) must be pushed significantly darker than linear 128.
        let mid = map_levels_value(166.0, bp, wp, 2.05, 0.30);
        assert!(mid > 0 && mid < 70, "expected darkened midtone ink, got {mid}");

        // Faint ruled line / header (~195) should stay clearly visible (< 215), not bleached white.
        let faint = map_levels_value(195.0, bp, wp, 2.05, 0.30);
        assert!(faint < 200 && faint > mid, "expected visible anti-aliased faint stroke, got {faint}");
    }

    #[test]
    fn replicate_border_normalization_prevents_dark_edge_artifacts() {
        // Uniform gray paper with subtle smooth gradient & a single dark stroke in the middle.
        let (w, h) = (96usize, 96usize);
        let mut plane = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let shade = 140.0 + (x as f32) * 0.45 + (y as f32) * 0.25;
                plane[y * w + x] = shade.round().clamp(0.0, 255.0) as u8;
            }
        }
        for x in 20..76 {
            plane[48 * w + x] = 35;
        }

        let bg = estimate_illumination_bg_replicate(&plane, w, h, 7, 7);
        // Edge pixels must match local illumination cleanly without zero-padding dark bands.
        let tl_norm = normalize_by_background(plane[0], bg[0]);
        let br_norm = normalize_by_background(plane[w * h - 1], bg[w * h - 1]);
        assert!(tl_norm >= 235.0, "top-left corner darkened unexpectedly: {tl_norm}");
        assert!(br_norm >= 235.0, "bottom-right corner darkened unexpectedly: {br_norm}");

        // Interior stroke must stay strongly separated after normalization.
        let stroke_norm = normalize_by_background(plane[48 * w + 48], bg[48 * w + 48]);
        assert!(stroke_norm < 90.0, "center stroke washed into background: {stroke_norm}");
    }

    #[test]
    fn isolated_speckle_removal_preserves_punctuation_and_removes_lone_dust() {
        let (w, h) = (48usize, 48usize);
        let mut img = vec![255u8; w * h];
        // Main letter stem at (24, 18..28) and dot of 'i' above it at (24, 14..15) (area 2, within halo 6px)
        for y in 18..=28 {
            img[y * w + 24] = 0;
            img[y * w + 25] = 0;
        }
        img[14 * w + 24] = 20;
        img[15 * w + 24] = 20;

        // Lone dust speck at top-left (6, 6) & (7, 6) (area 2, isolated > 6px away)
        img[6 * w + 6] = 40;
        img[6 * w + 7] = 40;

        remove_isolated_speckles(&mut img, w, h, 4, 220);

        assert_eq!(img[6 * w + 6], 255, "isolated speckle should be removed");
        assert_eq!(img[6 * w + 7], 255, "isolated speckle should be removed");
        assert_eq!(img[14 * w + 24], 20, "dot above 'i' near stem must remain");
        assert_eq!(img[20 * w + 24], 0, "main stroke must remain");
    }

    #[test]
    fn debug_stage_flag_writes_all_six_pipeline_stages() -> crate::models::AppResult<()> {
        let dir = std::env::temp_dir().join(format!("pindain_dbg_{}", uuid::Uuid::new_v4()));
        let mut cfg = ScanEnhanceConfig::cam_scanner_crisp();
        cfg.debug_output_dir = Some(dir.clone());
        cfg.deskew_max_deg = 0.0;

        let mut img = RgbImage::from_pixel(120, 120, Rgb([210, 212, 215]));
        for x in 15..105 {
            img.put_pixel(x, 60, Rgb([30, 32, 36]));
        }
        let out = enhance_scan_with_config(DynamicImage::ImageRgb8(img), &cfg);
        assert!(matches!(out, DynamicImage::ImageLuma8(_)));

        for stage in [
            "01_warped.png",
            "02_denoised.png",
            "03_background.png",
            "04_normalized.png",
            "05_levels.png",
            "06_final.png",
        ] {
            assert!(dir.join(stage).exists(), "missing debug stage {stage}");
        }
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
