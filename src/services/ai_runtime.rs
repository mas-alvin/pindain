//! Offline ONNX Runtime (`ort` dynamic loader) inference engine, model downloader & verifier.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use image::{imageops, DynamicImage, Rgb, RgbImage};
use ndarray::{Array4, IxDyn};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::{TensorRef, ValueType};
use sha2::{Digest, Sha256};
use tar::Archive;
use zip::ZipArchive;

use crate::models::{
    AiEngineStatus, AiInferenceReport, AiModelId, AiModelStatus, AiPackInstallState, AppError,
    AppResult, AppSettings, OcrParagraphBlock, OcrParagraphResponse, OcrTextLine, OrtRuntimeAsset,
};
use crate::services::scan_enhance::{enhance_scan_with_config, ScanEnhanceConfig};

const LATIN_DICT_RAW: &str = include_str!("latin_dict.txt");

struct ProcessOrtEnv {
    library_path: PathBuf,
    env: Environment,
}

static PROCESS_ORT_ENV: OnceLock<Mutex<Option<ProcessOrtEnv>>> = OnceLock::new();

fn process_ort_env() -> &'static Mutex<Option<ProcessOrtEnv>> {
    PROCESS_ORT_ENV.get_or_init(|| Mutex::new(None))
}

#[derive(Debug)]
struct LoadedSession {
    session: Session,
    input_name: String,
    output_name: String,
    input_shape: Vec<i64>,
    is_nhwc: bool,
    threads: usize,
}

/// Offline-first ONNX Runtime inference engine & verified model pack manager.
#[derive(Debug)]
pub struct AiInferenceService {
    models_dir: PathBuf,
    sessions: Mutex<HashMap<AiModelId, LoadedSession>>,
    active_download_label: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

impl AiInferenceService {
    /// Creates an inference service rooted inside `<app_data_dir>/ai_models`.
    pub fn new(app_data_dir: &Path) -> Self {
        let models_dir = app_data_dir.join("ai_models");
        let _ = std::fs::create_dir_all(&models_dir);
        Self {
            models_dir,
            sessions: Mutex::new(HashMap::new()),
            active_download_label: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    /// Returns the managed local model and runtime directory path.
    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// Resolves local disk path for a registered ONNX model pack.
    pub fn model_path(&self, id: AiModelId) -> PathBuf {
        self.models_dir.join(id.spec().file_name)
    }

    /// Resolves the managed dynamic ONNX Runtime path if targeting this platform.
    pub fn managed_runtime_path(&self) -> Option<PathBuf> {
        OrtRuntimeAsset::current_platform().map(|asset| self.models_dir.join(asset.library_file_name))
    }

    /// Discovers an existing ONNX Runtime shared library on the host without hitting the network.
    pub fn find_runtime_library(&self) -> Option<(PathBuf, &'static str)> {
        if let Ok(env_path) = std::env::var("PINDAIN_ORT_LIB_PATH") {
            let p = PathBuf::from(env_path.trim());
            if p.is_file() {
                return Some((p, "env"));
            }
        }

        let platform_lib = OrtRuntimeAsset::current_platform()
            .map(|a| a.library_file_name)
            .unwrap_or("libonnxruntime.so");

        let managed = self.models_dir.join(platform_lib);
        if managed.is_file() {
            return Some((managed, "managed_dir"));
        }

        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            for candidate in [
                dir.join(platform_lib),
                dir.join("lib").join(platform_lib),
                dir.join("ai_models").join(platform_lib),
            ] {
                if candidate.is_file() {
                    return Some((candidate, "bundled"));
                }
            }
        }

        for candidate in platform_system_ort_candidates(platform_lib) {
            if candidate.is_file() {
                return Some((candidate, "system"));
            }
        }

        None
    }

    /// Inspects local ONNX Runtime and verified model inventory cleanly (instant, no network).
    pub fn engine_status(&self) -> AiEngineStatus {
        let runtime_found = self.find_runtime_library();
        let active_download = self
            .active_download_label
            .lock()
            .ok()
            .and_then(|g| g.clone());
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());

        let mut core_ready = false;
        let mut models = Vec::with_capacity(AiModelId::ALL.len());
        for &id in AiModelId::ALL {
            let path = self.model_path(id);
            let spec = id.spec();
            let (state, installed_bytes) = if path.is_file() {
                let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                // Fast size check for responsive UI, then strict SHA-256 verification.
                if len == spec.size_bytes && verify_file_sha256(&path, spec.sha256).unwrap_or(false) {
                    if id == AiModelId::Span2xText {
                        core_ready = true;
                    }
                    (AiPackInstallState::InstalledVerified, len)
                } else {
                    (AiPackInstallState::VerificationFailed, len)
                }
            } else {
                (AiPackInstallState::NotInstalled, 0)
            };
            models.push(AiModelStatus {
                id,
                state,
                installed_bytes,
                local_path: path.to_string_lossy().into_owned(),
            });
        }

        AiEngineStatus {
            runtime_installed: runtime_found.is_some(),
            runtime_downloading: active_download.is_some(),
            runtime_path: runtime_found.as_ref().map(|(p, _)| p.to_string_lossy().into_owned()),
            runtime_source: runtime_found
                .map(|(_, src)| src.to_string())
                .unwrap_or_else(|| "missing".to_string()),
            models_dir: self.models_dir.to_string_lossy().into_owned(),
            core_ready,
            models,
            active_download_label: active_download,
            last_error,
        }
    }

    /// Ensures the dynamic ONNX Runtime shared library is loaded once per process.
    pub fn ensure_runtime_loaded(&self) -> AppResult<PathBuf> {
        let mutex = process_ort_env();
        let mut guard = mutex
            .lock()
            .map_err(|e| AppError::Ai(format!("ORT environment mutex poisoned: {e}")))?;
        if let Some(ref existing) = *guard {
            return Ok(existing.library_path.clone());
        }

        let (lib_path, _) = self.find_runtime_library().ok_or_else(|| {
            AppError::PlatformUnavailable(
                "Offline ONNX Runtime library not found. Install Core AI in Settings or import libonnxruntime.".into(),
            )
        })?;

        let env = ort::init_from(&lib_path)
            .map_err(|e| {
                AppError::Ai(format!(
                    "Failed loading ONNX Runtime from {}: {e}",
                    lib_path.display()
                ))
            })?
            .with_name("PindainAI")
            .build()
            .map_err(|e| AppError::Ai(format!("Failed initializing ORT environment: {e}")))?;

        *guard = Some(ProcessOrtEnv {
            library_path: lib_path.clone(),
            env,
        });
        Ok(lib_path)
    }

    fn effective_threads(settings: &AppSettings) -> usize {
        if settings.ai_threads > 0 {
            return (settings.ai_threads as usize).clamp(1, 16);
        }
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        cores.clamp(1, 4)
    }

    /// Loads or retrieves a cached `Session` for `model_id` after verifying its SHA-256 checksum.
    fn with_session<T>(
        &self,
        model_id: AiModelId,
        threads: usize,
        f: impl FnOnce(&mut LoadedSession) -> AppResult<T>,
    ) -> AppResult<T> {
        let model_path = self.model_path(model_id);
        let spec = model_id.spec();
        if !model_path.is_file() {
            return Err(AppError::PlatformUnavailable(format!(
                "AI model '{}' is not installed",
                spec.title
            )));
        }
        if !verify_file_sha256(&model_path, spec.sha256)? {
            return Err(AppError::Validation(format!(
                "AI model '{}' failed SHA-256 integrity check; re-download or re-import in Settings",
                spec.file_name
            )));
        }

        self.ensure_runtime_loaded()?;

        let mut map_guard = self
            .sessions
            .lock()
            .map_err(|e| AppError::Ai(format!("AI session cache poisoned: {e}")))?;

        let needs_reload = match map_guard.get(&model_id) {
            Some(existing) => existing.threads != threads,
            None => true,
        };

        if needs_reload {
            let env_mutex = process_ort_env();
            let env_guard = env_mutex
                .lock()
                .map_err(|e| AppError::Ai(format!("ORT environment poisoned: {e}")))?;
            let env_ref = env_guard.as_ref().ok_or_else(|| {
                AppError::Ai("ORT environment not initialized".to_string())
            })?;

            let session = Session::builder(&env_ref.env)
                .map_err(|e| AppError::Ai(format!("ORT session builder error: {e}")))?
                .with_optimization_level(GraphOptimizationLevel::Level3)
                .map_err(|e| AppError::Ai(format!("ORT optimization error: {e}")))?
                .with_intra_threads(threads)
                .map_err(|e| AppError::Ai(format!("ORT thread pool error: {e}")))?
                .commit_from_file(&model_path)
                .map_err(|e| {
                    AppError::Ai(format!(
                        "Failed loading ONNX model {}: {e}",
                        model_path.display()
                    ))
                })?;

            let loaded = inspect_loaded_session(session, threads)?;
            map_guard.insert(model_id, loaded);
        }

        let loaded = map_guard.get_mut(&model_id).ok_or_else(|| {
            AppError::Ai("Failed retrieving cached ONNX session".to_string())
        })?;
        f(loaded)
    }

    /// Runs the full Magic Pro offline enhancement pipeline on an already perspective-warped/rotated RGB image.
    /// Gracefully falls back to high-contrast `CamScannerCrisp` if ORT runtime or Core SPAN weights are absent.
    pub fn enhance_magic_pro(
        &self,
        warped_rgb: RgbImage,
        settings: &AppSettings,
    ) -> (DynamicImage, AiInferenceReport) {
        let started = Instant::now();
        let threads = Self::effective_threads(settings);
        let mut used_models = Vec::new();
        let mut current = warped_rgb;

        let status = self.engine_status();
        if !status.is_magic_pro_ready() {
            let reason = if !status.runtime_installed {
                "ONNX Runtime not installed yet; used enhanced classical crisp mode".to_string()
            } else {
                "Core SPAN 2x model not installed yet; used enhanced classical crisp mode".to_string()
            };
            let finished = finish_crisp_fallback(DynamicImage::ImageRgb8(current), true);
            return (
                finished,
                AiInferenceReport {
                    ai_applied: false,
                    used_models,
                    fallback_reason: Some(reason),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                },
            );
        }

        // Optional Stage 1: Curved-page unwarping (`UVDoc`) when installed & enabled.
        if settings.ai_enable_unwarp
            && matches!(status.model_state(AiModelId::UvDocUnwarp), AiPackInstallState::InstalledVerified)
        {
            match self.run_uvdoc_unwarp(&current, threads) {
                Ok(unwarped) => {
                    current = unwarped;
                    used_models.push(AiModelId::UvDocUnwarp);
                }
                Err(err) => {
                    tracing::warn!(%err, "Optional UVDoc unwarping skipped due to inference error");
                }
            }
        }

        // Optional Stage 2: Motion/focus deblurring (`NAFNet`) when installed & explicitly enabled.
        if settings.ai_enable_deblur
            && matches!(status.model_state(AiModelId::NafNetDeblur), AiPackInstallState::InstalledVerified)
        {
            match self.run_tiled_rgb_inference(AiModelId::NafNetDeblur, &current, 1, 512, 32, threads) {
                Ok(deblurred) => {
                    current = deblurred;
                    used_models.push(AiModelId::NafNetDeblur);
                }
                Err(err) => {
                    tracing::warn!(%err, "Optional NAFNet deblurring skipped due to inference error");
                }
            }
        }

        // Optional Stage 3: Retinex illumination shadow equalization (`DocShadowSd7k`).
        if settings.ai_enable_shadow_ai
            && matches!(status.model_state(AiModelId::DocShadowSd7k), AiPackInstallState::InstalledVerified)
        {
            match self.run_docshadow_residual(&current, threads) {
                Ok(lit) => {
                    current = lit;
                    used_models.push(AiModelId::DocShadowSd7k);
                }
                Err(err) => {
                    tracing::warn!(%err, "Optional DocShadow residual skipped due to inference error");
                }
            }
        }

        // Core Stage 4: Lightweight `SPAN 2x` text super-resolution & anti-JPEG cleanup.
        let mut fallback_reason = None;
        let span_input = cap_span_input_for_speed(current);
        let core_enhanced = match self.run_tiled_rgb_inference(
            AiModelId::Span2xText,
            &span_input,
            2,
            384,
            24,
            threads,
        ) {
            Ok(sr) => {
                used_models.push(AiModelId::Span2xText);
                sr
            }
            Err(err) => {
                tracing::warn!(%err, "Core SPAN 2x inference failed; falling back to classical crisp");
                fallback_reason = Some(err.to_string());
                let _ = self
                    .last_error
                    .lock()
                    .map(|mut g| *g = Some(err.to_string()));
                span_input
            }
        };

        let ai_applied = !used_models.is_empty();
        let finished = if ai_applied {
            enhance_scan_with_config(
                DynamicImage::ImageRgb8(core_enhanced),
                &ScanEnhanceConfig::magic_pro_finish(),
            )
        } else {
            finish_crisp_fallback(DynamicImage::ImageRgb8(core_enhanced), false)
        };

        (
            finished,
            AiInferenceReport {
                ai_applied,
                used_models,
                fallback_reason,
                elapsed_ms: started.elapsed().as_millis() as u64,
            },
        )
    }

    /// Runs tiled NCHW/NHWC RGB inference with mirror padding & 2D feather blending (zero tile seams).
    pub fn run_tiled_rgb_inference(
        &self,
        model_id: AiModelId,
        rgb: &RgbImage,
        scale: u32,
        tile_size: u32,
        overlap: u32,
        threads: usize,
    ) -> AppResult<RgbImage> {
        let (src_w, src_h) = rgb.dimensions();
        if src_w == 0 || src_h == 0 {
            return Err(AppError::Validation("Cannot run ONNX inference on empty image".into()));
        }

        let tiles = compute_tile_windows(src_w, src_h, tile_size.max(64), overlap.min(tile_size / 3));
        let out_w = src_w.saturating_mul(scale.max(1));
        let out_h = src_h.saturating_mul(scale.max(1));
        let out_pixels = (out_w as usize).saturating_mul(out_h as usize);
        let mut accum_rgb = vec![0.0_f32; out_pixels * 3];
        let mut accum_weight = vec![0.0_f32; out_pixels];

        self.with_session(model_id, threads, |loaded| {
            for tile in tiles {
                let tensor = encode_rgb_crop_tensor(rgb, &tile, loaded.is_nhwc);
                let out_tensor = run_single_f32_tensor(loaded, tensor)?;
                let tile_out = decode_rgb_tensor(&out_tensor, tile.w * scale, tile.h * scale)?;
                accumulate_feathered_tile(
                    &tile_out,
                    tile.w * scale,
                    tile.h * scale,
                    tile.x * scale,
                    tile.y * scale,
                    out_w,
                    out_h,
                    overlap * scale,
                    tile.x > 0,
                    tile.y > 0,
                    tile.x + tile.w < src_w,
                    tile.y + tile.h < src_h,
                    &mut accum_rgb,
                    &mut accum_weight,
                );
            }
            Ok(())
        })?;

        Ok(finalize_accumulated_rgb(&accum_rgb, &accum_weight, out_w, out_h))
    }

    /// Runs 100% offline PaddleOCR (`det_v3.onnx` + `rec_latin.onnx`) and reconstructs formatted paragraphs.
    pub fn run_offline_paddle_ocr(
        &self,
        img: &DynamicImage,
        settings: &AppSettings,
    ) -> AppResult<OcrParagraphResponse> {
        let status = self.engine_status();
        if !status.is_offline_ocr_ready() {
            return Err(AppError::PlatformUnavailable(
                "Offline OCR ONNX models (OcrDetV3 + OcrRecLatin) are not installed".into(),
            ));
        }

        let threads = Self::effective_threads(settings);
        let rgb = img.to_rgb8();
        let (src_w, src_h) = rgb.dimensions();
        if src_w < 16 || src_h < 16 {
            return Ok(OcrParagraphResponse {
                position_detail: Vec::new(),
            });
        }

        // Step 1: Detect text region bounding boxes via DBNet (`det_v3.onnx`).
        let boxes = self.with_session(AiModelId::OcrDetV3, threads, |det_sess| {
            run_paddle_det(det_sess, &rgb)
        })?;
        if boxes.is_empty() {
            return Ok(OcrParagraphResponse {
                position_detail: Vec::new(),
            });
        }

        // Step 2: Cluster into visual reading-order rows cleanly preserving tabular key-value columns.
        let rows = group_ocr_boxes_into_rows(&boxes);
        let dict: Vec<&str> = LATIN_DICT_RAW.lines().collect();

        // Step 3: Recognize every line segment via CRNN (`rec_latin.onnx`, H=48).
        let recognized_rows = self.with_session(AiModelId::OcrRecLatin, threads, |rec_sess| {
            let mut out_rows: Vec<(f32, f32, String)> = Vec::with_capacity(rows.len());
            for row in &rows {
                let mut row_buf = String::new();
                let mut row_y0 = f32::MAX;
                let mut row_y1 = 0.0_f32;
                let mut prev_x1: Option<f32> = None;

                for b in row {
                    row_y0 = row_y0.min(b.y0);
                    row_y1 = row_y1.max(b.y1);
                    let x0 = b.x0.round().max(0.0) as u32;
                    let y0 = b.y0.round().max(0.0) as u32;
                    let x1 = b.x1.round().min(src_w as f32) as u32;
                    let y1 = b.y1.round().min(src_h as f32) as u32;
                    let cw = x1.saturating_sub(x0);
                    let ch = y1.saturating_sub(y0);
                    if cw < 4 || ch < 4 {
                        continue;
                    }

                    let crop = imageops::crop_imm(&rgb, x0, y0, cw, ch).to_image();
                    let (txt, _conf) = run_paddle_rec_line(rec_sess, &crop, &dict)?;
                    let trimmed = txt.trim();
                    if trimmed.is_empty() {
                        continue;
                    }

                    if let Some(px1) = prev_x1 {
                        let gap = b.x0 - px1;
                        let line_h = (b.y1 - b.y0).max(8.0);
                        if gap > line_h * 2.8 {
                            row_buf.push_str("    ");
                        } else {
                            row_buf.push(' ');
                        }
                    }
                    row_buf.push_str(trimmed);
                    prev_x1 = Some(b.x1);
                }

                if !row_buf.trim().is_empty() {
                    out_rows.push((row_y0, row_y1, row_buf));
                }
            }
            Ok(out_rows)
        })?;

        // Step 4: Group lines into structured paragraph blocks using vertical line-spacing gaps.
        let mut blocks = Vec::new();
        let mut cur_lines: Vec<OcrTextLine> = Vec::new();
        let avg_h = if recognized_rows.is_empty() {
            24.0
        } else {
            recognized_rows
                .iter()
                .map(|(y0, y1, _)| (y1 - y0).max(6.0))
                .sum::<f32>()
                / (recognized_rows.len() as f32)
        };

        let mut prev_y1: Option<f32> = None;
        for (y0, y1, text) in recognized_rows {
            if let Some(py1) = prev_y1
                && (y0 - py1) > avg_h * 0.85
                && !cur_lines.is_empty()
            {
                blocks.push(OcrParagraphBlock {
                    lines: std::mem::take(&mut cur_lines),
                });
            }
            cur_lines.push(OcrTextLine { text });
            prev_y1 = Some(y1);
        }
        if !cur_lines.is_empty() {
            blocks.push(OcrParagraphBlock { lines: cur_lines });
        }

        Ok(OcrParagraphResponse {
            position_detail: blocks,
        })
    }

    /// Runs `UVDoc` page unwarping (`[1, 3, 712, 488]` BGR -> `[1, 2, 45, 31]` grid remap or `[1, 3, H, W]` RGB).
    fn run_uvdoc_unwarp(&self, rgb: &RgbImage, threads: usize) -> AppResult<RgbImage> {
        let (src_w, src_h) = rgb.dimensions();
        if src_w < 32 || src_h < 32 {
            return Ok(rgb.clone());
        }

        self.with_session(AiModelId::UvDocUnwarp, threads, |loaded| {
            let in_h = positive_dim_or(&loaded.input_shape, 2, 712);
            let in_w = positive_dim_or(&loaded.input_shape, 3, 488);
            let resized = imageops::resize(rgb, in_w as u32, in_h as u32, imageops::FilterType::Triangle);

            // PaddleX UVDoc expects BGR float [0..1] in NCHW `[1, 3, in_h, in_w]`.
            let mut data = vec![0.0_f32; 3 * in_h * in_w];
            let plane = in_h * in_w;
            for y in 0..in_h {
                for x in 0..in_w {
                    let p = resized.get_pixel(x as u32, y as u32);
                    let idx = y * in_w + x;
                    data[idx] = f32::from(p[2]) / 255.0;
                    data[plane + idx] = f32::from(p[1]) / 255.0;
                    data[2 * plane + idx] = f32::from(p[0]) / 255.0;
                }
            }
            let input_arr = Array4::from_shape_vec((1, 3, in_h, in_w), data)
                .map_err(|e| AppError::Ai(format!("UVDoc tensor shape error: {e}")))?
                .into_dyn();

            let out = run_single_f32_tensor(loaded, input_arr)?;
            let shape = out.shape();
            if shape.len() == 4 && shape[1] == 2 && shape[2] >= 2 && shape[3] >= 2 {
                let grid_h = shape[2];
                let grid_w = shape[3];
                let raw = out
                    .as_slice()
                    .ok_or_else(|| AppError::Ai("Non-contiguous UVDoc grid output".into()))?;
                return remap_rgb_with_normalized_grid(rgb, raw, grid_w, grid_h);
            }
            if shape.len() == 4 && shape[1] == 3 {
                let gh = shape[2] as u32;
                let gw = shape[3] as u32;
                let bgr_bytes = decode_rgb_tensor(&out, gw, gh)?;
                // Swap BGR back to RGB cleanly.
                let mut unwarped = RgbImage::new(gw, gh);
                for (px, dst) in bgr_bytes.pixels().zip(unwarped.pixels_mut()) {
                    *dst = Rgb([px[2], px[1], px[0]]);
                }
                if gw != src_w || gh != src_h {
                    return Ok(imageops::resize(
                        &unwarped,
                        src_w,
                        src_h,
                        imageops::FilterType::CatmullRom,
                    ));
                }
                return Ok(unwarped);
            }

            Err(AppError::Ai(format!(
                "Unexpected UVDoc output tensor shape: {:?}",
                shape
            )))
        })
    }

    /// Runs `DocShadowSd7k` at low resolution (`<= 512px`, padded to multiple of 128) and applies
    /// bilinear illumination gain residual back onto full-resolution `rgb` (zero text blur).
    fn run_docshadow_residual(&self, rgb: &RgbImage, threads: usize) -> AppResult<RgbImage> {
        let (src_w, src_h) = rgb.dimensions();
        let long = src_w.max(src_h).max(1);
        let ratio = (512.0_f32 / (long as f32)).min(1.0);
        let work_w = ((src_w as f32 * ratio).round() as u32).clamp(16, 512);
        let work_h = ((src_h as f32 * ratio).round() as u32).clamp(16, 512);
        let pad_w = work_w.div_ceil(128) * 128;
        let pad_h = work_h.div_ceil(128) * 128;

        let scaled = imageops::resize(rgb, work_w, work_h, imageops::FilterType::Triangle);
        let mut padded = RgbImage::new(pad_w, pad_h);
        for y in 0..pad_h {
            let sy = y.min(work_h.saturating_sub(1));
            for x in 0..pad_w {
                let sx = x.min(work_w.saturating_sub(1));
                padded.put_pixel(x, y, *scaled.get_pixel(sx, sy));
            }
        }

        let gain_map = self.with_session(AiModelId::DocShadowSd7k, threads, |loaded| {
            let window = TileWindow {
                x: 0,
                y: 0,
                w: pad_w,
                h: pad_h,
            };
            let input_arr = encode_rgb_crop_tensor(&padded, &window, loaded.is_nhwc);
            let out = run_single_f32_tensor(loaded, input_arr)?;
            let out_rgb = decode_rgb_tensor(&out, pad_w, pad_h)?;

            let mut gains = vec![1.0_f32; (work_w * work_h * 3) as usize];
            for y in 0..work_h {
                for x in 0..work_w {
                    let src_px = padded.get_pixel(x, y);
                    let dst_px = out_rgb.get_pixel(x, y);
                    let base = ((y * work_w + x) * 3) as usize;
                    for c in 0..3 {
                        let in_f = (f32::from(src_px[c]) / 255.0).max(0.035);
                        let out_f = f32::from(dst_px[c]) / 255.0;
                        gains[base + c] = (out_f / in_f).clamp(0.35, 6.0);
                    }
                }
            }
            Ok(gains)
        })?;

        Ok(apply_bilinear_illumination_gains(rgb, &gain_map, work_w, work_h))
    }

    /// Downloads, verifies SHA-256, and atomically installs `model_id` into `<models_dir>`.
    pub async fn download_model(
        &self,
        model_id: AiModelId,
        mut on_progress: impl FnMut(u8),
    ) -> AppResult<PathBuf> {
        let spec = model_id.spec();
        std::fs::create_dir_all(&self.models_dir)?;
        let _ = self
            .active_download_label
            .lock()
            .map(|mut g| *g = Some(spec.title.to_string()));
        let _ = self.last_error.lock().map(|mut g| *g = None);

        let dest = self.model_path(model_id);
        let result = self
            .stream_verified_download(
                spec.url,
                &dest,
                Some(spec.size_bytes),
                Some(spec.sha256),
                &mut on_progress,
            )
            .await;

        let _ = self.active_download_label.lock().map(|mut g| *g = None);
        match result {
            Ok(()) => {
                let _ = self.sessions.lock().map(|mut g| g.remove(&model_id));
                Ok(dest)
            }
            Err(err) => {
                let _ = self.last_error.lock().map(|mut g| *g = Some(err.to_string()));
                Err(err)
            }
        }
    }

    /// Downloads, verifies, and extracts the official ONNX Runtime `v1.31.0` shared library for the current OS.
    pub async fn download_runtime(&self, mut on_progress: impl FnMut(u8)) -> AppResult<PathBuf> {
        let asset = OrtRuntimeAsset::current_platform().ok_or_else(|| {
            AppError::PlatformUnavailable(
                "Automatic ORT download is not preconfigured for this CPU/OS; import libonnxruntime manually.".into(),
            )
        })?;
        std::fs::create_dir_all(&self.models_dir)?;

        let _ = self
            .active_download_label
            .lock()
            .map(|mut g| *g = Some(format!("ONNX Runtime ({})", asset.platform_tag)));
        let _ = self.last_error.lock().map(|mut g| *g = None);

        let archive_path = self.models_dir.join(format!("{}.tmp", asset.archive_name));
        let dl_res = self
            .stream_verified_download(
                asset.url,
                &archive_path,
                Some(asset.expected_bytes),
                asset.expected_sha256,
                &mut on_progress,
            )
            .await;

        if let Err(err) = dl_res {
            let _ = std::fs::remove_file(&archive_path);
            let _ = self.active_download_label.lock().map(|mut g| *g = None);
            let _ = self.last_error.lock().map(|mut g| *g = Some(err.to_string()));
            return Err(err);
        }

        let target_lib = self.models_dir.join(asset.library_file_name);
        let extract_res = extract_ort_shared_library(&archive_path, &target_lib, asset.library_file_name);
        let _ = std::fs::remove_file(&archive_path);
        let _ = self.active_download_label.lock().map(|mut g| *g = None);

        match extract_res {
            Ok(()) => {
                on_progress(100);
                Ok(target_lib)
            }
            Err(err) => {
                let _ = self.last_error.lock().map(|mut g| *g = Some(err.to_string()));
                Err(err)
            }
        }
    }

    /// Removes an installed optional or core model file and invalidates its cached session.
    pub fn remove_model(&self, model_id: AiModelId) -> AppResult<()> {
        let _ = self.sessions.lock().map(|mut g| g.remove(&model_id));
        let path = self.model_path(model_id);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    /// Imports an offline `.onnx` model file or `libonnxruntime` shared library picked locally by the user.
    pub fn import_local_model(&self, source_path: &Path, model_id: AiModelId) -> AppResult<PathBuf> {
        if !source_path.is_file() {
            return Err(AppError::Validation("Selected model file does not exist".into()));
        }
        std::fs::create_dir_all(&self.models_dir)?;
        let spec = model_id.spec();
        if !verify_file_sha256(source_path, spec.sha256)? {
            return Err(AppError::Validation(format!(
                "Selected file does not match SHA-256 digest for {}",
                spec.file_name
            )));
        }
        let dest = self.model_path(model_id);
        let tmp = self.models_dir.join(format!("{}.part", spec.file_name));
        std::fs::copy(source_path, &tmp)?;
        std::fs::rename(&tmp, &dest)?;
        let _ = self.sessions.lock().map(|mut g| g.remove(&model_id));
        Ok(dest)
    }

    /// Imports an offline `libonnxruntime.{so,dll,dylib}` shared library into `<models_dir>`.
    pub fn import_local_runtime(&self, source_path: &Path) -> AppResult<PathBuf> {
        if !source_path.is_file() {
            return Err(AppError::Validation("Selected runtime library does not exist".into()));
        }
        let lib_name = OrtRuntimeAsset::current_platform()
            .map(|a| a.library_file_name)
            .unwrap_or("libonnxruntime.so");
        std::fs::create_dir_all(&self.models_dir)?;
        let dest = self.models_dir.join(lib_name);
        let tmp = self.models_dir.join(format!("{lib_name}.part"));
        std::fs::copy(source_path, &tmp)?;
        std::fs::rename(&tmp, &dest)?;
        Ok(dest)
    }

    async fn stream_verified_download(
        &self,
        url: &str,
        dest: &Path,
        expected_bytes: Option<u64>,
        expected_sha256: Option<&str>,
        on_progress: &mut dyn FnMut(u8),
    ) -> AppResult<()> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .user_agent("Pindain-App/0.1 (Offline ONNX Installer)")
            .build()?;

        let mut resp = client.get(url).send().await?;

        if !resp.status().is_success() {
            return Err(AppError::Ai(format!(
                "Download failed with HTTP {}",
                resp.status()
            )));
        }

        let total = resp.content_length().or(expected_bytes).unwrap_or(0);
        let part_path = dest.with_extension("part");
        let mut out_file = std::fs::File::create(&part_path)?;
        let mut hasher = Sha256::new();
        let mut received: u64 = 0;

        while let Some(chunk) = resp.chunk().await? {
            std::io::Write::write_all(&mut out_file, &chunk)?;
            hasher.update(&chunk);
            received = received.saturating_add(chunk.len() as u64);
            if let Some(pct) = received.saturating_mul(100).checked_div(total) {
                on_progress(pct.min(99) as u8);
            }
        }
        std::io::Write::flush(&mut out_file)?;
        drop(out_file);

        if let Some(exp_len) = expected_bytes
            && received != exp_len
        {
            let _ = std::fs::remove_file(&part_path);
            return Err(AppError::Validation(format!(
                "Downloaded byte size mismatch: got {received}, expected {exp_len}"
            )));
        }
        if let Some(exp_sha) = expected_sha256 {
            let actual = hex_lower(&hasher.finalize());
            if !actual.eq_ignore_ascii_case(exp_sha) {
                let _ = std::fs::remove_file(&part_path);
                return Err(AppError::Validation(format!(
                    "SHA-256 verification failed: got {actual}, expected {exp_sha}"
                )));
            }
        }

        std::fs::rename(&part_path, dest)?;
        on_progress(100);
        Ok(())
    }
}

fn finish_crisp_fallback(img: DynamicImage, allow_classical_upscale: bool) -> DynamicImage {
    let prepared = if allow_classical_upscale {
        let long_edge = img.width().max(img.height());
        if (420..1950).contains(&long_edge) {
            let scale = (2200.0_f32 / (long_edge as f32)).clamp(1.0, 2.65);
            let nw = ((img.width() as f32) * scale).round().max(1.0) as u32;
            let nh = ((img.height() as f32) * scale).round().max(1.0) as u32;
            img.resize_exact(nw, nh, imageops::FilterType::Lanczos3)
        } else {
            img
        }
    } else {
        img
    };
    enhance_scan_with_config(prepared, &ScanEnhanceConfig::magic_color())
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OcrTextBox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub score: f32,
}

fn run_paddle_det(det_sess: &mut LoadedSession, rgb: &RgbImage) -> AppResult<Vec<OcrTextBox>> {
    let (src_w, src_h) = rgb.dimensions();
    let max_side = src_w.max(src_h).max(1) as f32;
    let target_long = max_side.clamp(960.0, 1408.0);
    let ratio = target_long / max_side;
    let det_w = (((src_w as f32 * ratio) / 32.0).round().max(1.0) as u32) * 32;
    let det_h = (((src_h as f32 * ratio) / 32.0).round().max(1.0) as u32) * 32;
    let resized = imageops::resize(rgb, det_w, det_h, imageops::FilterType::Triangle);

    let mean = [0.485_f32, 0.456, 0.406];
    let std = [0.229_f32, 0.224, 0.225];
    let hw = (det_w as usize).saturating_mul(det_h as usize);
    let mut data = vec![0.0_f32; 3 * hw];
    for y in 0..det_h as usize {
        for x in 0..det_w as usize {
            let p = resized.get_pixel(x as u32, y as u32);
            let idx = y * (det_w as usize) + x;
            data[idx] = (f32::from(p[2]) / 255.0 - mean[0]) / std[0];
            data[hw + idx] = (f32::from(p[1]) / 255.0 - mean[1]) / std[1];
            data[2 * hw + idx] = (f32::from(p[0]) / 255.0 - mean[2]) / std[2];
        }
    }

    let arr = Array4::from_shape_vec((1, 3, det_h as usize, det_w as usize), data)
        .map_err(|e| AppError::Ai(format!("Paddle det shape error: {e}")))?
        .into_dyn();
    let pred = run_single_f32_tensor(det_sess, arr)?;
    let shape = pred.shape();
    if shape.len() != 4 || shape[2] == 0 || shape[3] == 0 {
        return Err(AppError::Ai(format!("Unexpected OCR det shape: {:?}", shape)));
    }
    let ph = shape[2];
    let pw = shape[3];
    let slice = pred
        .as_slice()
        .ok_or_else(|| AppError::Ai("Non-contiguous OCR det probability map".into()))?;

    let mut visited = vec![false; pw * ph];
    let mut q = VecDeque::with_capacity(256);
    let mut boxes = Vec::new();
    let sx = src_w as f32 / pw as f32;
    let sy = src_h as f32 / ph as f32;

    for sy_i in 0..ph {
        for sx_i in 0..pw {
            let idx0 = sy_i * pw + sx_i;
            if visited[idx0] || slice[idx0] <= 0.28 {
                continue;
            }
            visited[idx0] = true;
            q.clear();
            q.push_back((sx_i, sy_i));
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx_i, sx_i, sy_i, sy_i);
            let mut sum_p = 0.0_f32;
            let mut area = 0_usize;

            while let Some((cx, cy)) = q.pop_front() {
                let cidx = cy * pw + cx;
                sum_p += slice[cidx];
                area += 1;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                for dy in -1_isize..=1 {
                    let ny = cy as isize + dy;
                    if ny < 0 || ny >= ph as isize {
                        continue;
                    }
                    for dx in -1_isize..=1 {
                        let nx = cx as isize + dx;
                        if nx < 0 || nx >= pw as isize {
                            continue;
                        }
                        let nidx = (ny as usize) * pw + (nx as usize);
                        if !visited[nidx] && slice[nidx] > 0.28 {
                            visited[nidx] = true;
                            q.push_back((nx as usize, ny as usize));
                        }
                    }
                }
            }

            let bw = (max_x - min_x + 1) as f32;
            let bh = (max_y - min_y + 1) as f32;
            if area < 6 || bh < 2.0 || bw < 3.0 {
                continue;
            }
            let mean_score = sum_p / area as f32;
            if mean_score < 0.45 {
                continue;
            }

            let d = (bw * bh * 1.55) / (2.0 * (bw + bh)).max(1.0);
            let pad_x = (d * 1.15).max(2.0);
            let pad_y = (d * 0.95).max(2.0);
            let x0 = ((min_x as f32 - pad_x) * sx).clamp(0.0, src_w as f32);
            let x1 = ((max_x as f32 + 1.0 + pad_x) * sx).clamp(0.0, src_w as f32);
            let y0 = ((min_y as f32 - pad_y) * sy).clamp(0.0, src_h as f32);
            let y1 = ((max_y as f32 + 1.0 + pad_y) * sy).clamp(0.0, src_h as f32);
            if x1 - x0 >= 4.0 && y1 - y0 >= 4.0 {
                boxes.push(OcrTextBox {
                    x0,
                    y0,
                    x1,
                    y1,
                    score: mean_score,
                });
            }
        }
    }

    Ok(boxes)
}

pub(crate) fn group_ocr_boxes_into_rows(boxes: &[OcrTextBox]) -> Vec<Vec<OcrTextBox>> {
    if boxes.is_empty() {
        return Vec::new();
    }
    let mut sorted = boxes.to_vec();
    sorted.sort_by(|a, b| {
        let ca = (a.y0 + a.y1) * 0.5;
        let cb = (b.y0 + b.y1) * 0.5;
        ca.total_cmp(&cb).then(a.x0.total_cmp(&b.x0))
    });

    let mut rows: Vec<(f32, f32, Vec<OcrTextBox>)> = Vec::new();
    for b in sorted {
        let cy = (b.y0 + b.y1) * 0.5;
        let bh = (b.y1 - b.y0).max(4.0);
        if let Some((row_cy, row_h, items)) = rows.last_mut() {
            let tol = row_h.min(bh) * 0.52;
            if (cy - *row_cy).abs() <= tol {
                let n = items.len() as f32;
                *row_cy = (*row_cy * n + cy) / (n + 1.0);
                *row_h = (*row_h * n + bh) / (n + 1.0);
                items.push(b);
                continue;
            }
        }
        rows.push((cy, bh, vec![b]));
    }

    let mut out = Vec::with_capacity(rows.len());
    for (_, _, mut items) in rows {
        items.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        out.push(items);
    }
    out
}

fn run_paddle_rec_line(
    rec_sess: &mut LoadedSession,
    crop: &RgbImage,
    dict: &[&str],
) -> AppResult<(String, f32)> {
    let (cw, ch) = crop.dimensions();
    let target_h = 48_u32;
    let target_w = (((cw as f32 / ch.max(1) as f32) * target_h as f32).ceil() as u32).clamp(16, 1280);
    let resized = imageops::resize(crop, target_w, target_h, imageops::FilterType::Triangle);

    let hw = (target_h as usize).saturating_mul(target_w as usize);
    let mut rec_data = vec![0.0_f32; 3 * hw];
    for y in 0..target_h as usize {
        for x in 0..target_w as usize {
            let px = resized.get_pixel(x as u32, y as u32);
            let idx = y * (target_w as usize) + x;
            rec_data[idx] = (f32::from(px[2]) / 255.0 - 0.5) / 0.5;
            rec_data[hw + idx] = (f32::from(px[1]) / 255.0 - 0.5) / 0.5;
            rec_data[2 * hw + idx] = (f32::from(px[0]) / 255.0 - 0.5) / 0.5;
        }
    }

    let arr = Array4::from_shape_vec((1, 3, target_h as usize, target_w as usize), rec_data)
        .map_err(|e| AppError::Ai(format!("Paddle rec shape error: {e}")))?
        .into_dyn();
    let pred = run_single_f32_tensor(rec_sess, arr)?;
    let sh = pred.shape();
    if sh.len() != 3 || sh[1] == 0 || sh[2] == 0 {
        return Err(AppError::Ai(format!("Unexpected OCR rec shape: {:?}", sh)));
    }
    let sl = pred
        .as_slice()
        .ok_or_else(|| AppError::Ai("Non-contiguous OCR rec output tensor".into()))?;
    Ok(ctc_decode_latin(sl, sh[1], sh[2], dict))
}

pub(crate) fn ctc_decode_latin(
    probs: &[f32],
    seq_len: usize,
    num_cls: usize,
    dict: &[&str],
) -> (String, f32) {
    let mut text = String::new();
    let mut last_idx = 0_usize;
    let mut sum_conf = 0.0_f32;
    let mut count = 0_usize;

    for t in 0..seq_len {
        let start = t.saturating_mul(num_cls);
        let end = start.saturating_add(num_cls).min(probs.len());
        if start >= end {
            break;
        }
        let row = &probs[start..end];
        let mut best_idx = 0_usize;
        let mut best_val = f32::NEG_INFINITY;
        for (c, &v) in row.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = c;
            }
        }
        if best_idx != 0 && best_idx != last_idx {
            if best_idx == dict.len() + 1 {
                text.push(' ');
            } else if let Some(ch) = dict.get(best_idx - 1) {
                text.push_str(ch);
            }
            sum_conf += best_val;
            count += 1;
        }
        last_idx = best_idx;
    }

    let conf = if count > 0 { sum_conf / count as f32 } else { 0.0 };
    (text, conf)
}

fn cap_span_input_for_speed(rgb: RgbImage) -> RgbImage {
    let (w, h) = rgb.dimensions();
    let long = w.max(h);
    if long <= 1500 {
        return rgb;
    }
    let scale = 1500.0_f32 / (long as f32);
    let nw = ((w as f32) * scale).round().max(32.0) as u32;
    let nh = ((h as f32) * scale).round().max(32.0) as u32;
    imageops::resize(&rgb, nw, nh, imageops::FilterType::CatmullRom)
}

fn inspect_loaded_session(session: Session, threads: usize) -> AppResult<LoadedSession> {
    let first_in = session
        .inputs()
        .first()
        .ok_or_else(|| AppError::Ai("ONNX model defines no inputs".into()))?;
    let first_out = session
        .outputs()
        .first()
        .ok_or_else(|| AppError::Ai("ONNX model defines no outputs".into()))?;

    let in_shape = extract_shape(first_in.dtype())?;
    let is_nhwc = in_shape.len() == 4 && in_shape.get(3).copied() == Some(3) && in_shape.get(1).copied() != Some(3);

    Ok(LoadedSession {
        input_name: first_in.name().to_string(),
        output_name: first_out.name().to_string(),
        input_shape: in_shape,
        is_nhwc,
        threads,
        session,
    })
}

fn extract_shape(dtype: &ValueType) -> AppResult<Vec<i64>> {
    match dtype {
        ValueType::Tensor { shape, .. } => Ok(shape.iter().copied().collect()),
        other => Err(AppError::Ai(format!(
            "Unsupported non-tensor ONNX IO type: {other:?}"
        ))),
    }
}

fn positive_dim_or(shape: &[i64], index: usize, fallback: usize) -> usize {
    shape
        .get(index)
        .copied()
        .filter(|&v| v > 0)
        .map(|v| v as usize)
        .unwrap_or(fallback)
}

fn run_single_f32_tensor(
    loaded: &mut LoadedSession,
    input: ndarray::ArrayD<f32>,
) -> AppResult<ndarray::ArrayD<f32>> {
    let input_ref = TensorRef::from_array_view(&input)
        .map_err(|e| AppError::Ai(format!("Failed wrapping tensor view: {e}")))?;
    let outputs = loaded
        .session
        .run(ort::inputs![loaded.input_name.as_str() => input_ref])
        .map_err(|e| AppError::Ai(format!("ONNX Runtime inference failed: {e}")))?;
    let out_val = outputs
        .get(loaded.output_name.as_str())
        .ok_or_else(|| AppError::Ai("Missing ONNX output tensor".into()))?;
    let view = out_val
        .try_extract_array::<f32>()
        .map_err(|e| AppError::Ai(format!("Failed reading f32 output tensor: {e}")))?;
    Ok(view.to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TileWindow {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

pub(crate) fn compute_tile_windows(
    width: u32,
    height: u32,
    tile_size: u32,
    overlap: u32,
) -> Vec<TileWindow> {
    let tw = tile_size.min(width).max(1);
    let th = tile_size.min(height).max(1);
    let step_x = tw.saturating_sub(overlap).max(1);
    let step_y = th.saturating_sub(overlap).max(1);

    let xs = axis_starts(width, tw, step_x);
    let ys = axis_starts(height, th, step_y);
    let mut windows = Vec::with_capacity(xs.len() * ys.len());
    for y in ys {
        for &x in &xs {
            windows.push(TileWindow {
                x,
                y,
                w: tw.min(width.saturating_sub(x)),
                h: th.min(height.saturating_sub(y)),
            });
        }
    }
    windows
}

fn axis_starts(total: u32, win: u32, step: u32) -> Vec<u32> {
    if total <= win {
        return vec![0];
    }
    let mut starts = Vec::new();
    let mut cur = 0_u32;
    loop {
        if cur + win >= total {
            starts.push(total - win);
            break;
        }
        starts.push(cur);
        cur = cur.saturating_add(step);
    }
    starts
}

fn encode_rgb_crop_tensor(rgb: &RgbImage, win: &TileWindow, is_nhwc: bool) -> ndarray::ArrayD<f32> {
    let w = win.w as usize;
    let h = win.h as usize;
    if is_nhwc {
        let mut data = Vec::with_capacity(h * w * 3);
        for dy in 0..win.h {
            for dx in 0..win.w {
                let p = rgb.get_pixel(win.x + dx, win.y + dy);
                data.push(f32::from(p[0]) / 255.0);
                data.push(f32::from(p[1]) / 255.0);
                data.push(f32::from(p[2]) / 255.0);
            }
        }
        Array4::from_shape_vec((1, h, w, 3), data)
            .map(|a| a.into_dyn())
            .unwrap_or_else(|_| ndarray::ArrayD::zeros(IxDyn(&[1, h, w, 3])))
    } else {
        let plane = h * w;
        let mut data = vec![0.0_f32; 3 * plane];
        for dy in 0..win.h {
            let row_off = (dy as usize) * w;
            for dx in 0..win.w {
                let p = rgb.get_pixel(win.x + dx, win.y + dy);
                let idx = row_off + (dx as usize);
                data[idx] = f32::from(p[0]) / 255.0;
                data[plane + idx] = f32::from(p[1]) / 255.0;
                data[2 * plane + idx] = f32::from(p[2]) / 255.0;
            }
        }
        Array4::from_shape_vec((1, 3, h, w), data)
            .map(|a| a.into_dyn())
            .unwrap_or_else(|_| ndarray::ArrayD::zeros(IxDyn(&[1, 3, h, w])))
    }
}

fn decode_rgb_tensor(tensor: &ndarray::ArrayD<f32>, expected_w: u32, expected_h: u32) -> AppResult<RgbImage> {
    let shape = tensor.shape();
    if shape.len() != 4 {
        return Err(AppError::Ai(format!(
            "Expected 4D image tensor, got {:?}",
            shape
        )));
    }
    let slice = tensor
        .as_slice()
        .ok_or_else(|| AppError::Ai("Output image tensor is not contiguous".into()))?;

    let is_nhwc = shape[3] == 3 && shape[1] != 3;
    let (h, w) = if is_nhwc {
        (shape[1], shape[2])
    } else {
        (shape[2], shape[3])
    };
    if w == 0 || h == 0 {
        return Err(AppError::Ai("Empty output tensor dimensions".into()));
    }

    let mut out = RgbImage::new(w as u32, h as u32);
    if is_nhwc {
        for y in 0..h {
            for x in 0..w {
                let base = (y * w + x) * 3;
                let r = (slice.get(base).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (slice.get(base + 1).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                let b = (slice.get(base + 2).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                out.put_pixel(x as u32, y as u32, Rgb([r, g, b]));
            }
        }
    } else {
        let plane = h * w;
        for y in 0..h {
            let row_off = y * w;
            for x in 0..w {
                let idx = row_off + x;
                let r = (slice.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (slice.get(plane + idx).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                let b = (slice.get(2 * plane + idx).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                out.put_pixel(x as u32, y as u32, Rgb([r, g, b]));
            }
        }
    }

    if (w as u32) != expected_w || (h as u32) != expected_h {
        Ok(imageops::resize(
            &out,
            expected_w,
            expected_h,
            imageops::FilterType::Triangle,
        ))
    } else {
        Ok(out)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn accumulate_feathered_tile(
    tile: &RgbImage,
    tile_w: u32,
    tile_h: u32,
    dst_x: u32,
    dst_y: u32,
    full_w: u32,
    full_h: u32,
    feather: u32,
    fade_left: bool,
    fade_top: bool,
    fade_right: bool,
    fade_bottom: bool,
    accum_rgb: &mut [f32],
    accum_weight: &mut [f32],
) {
    let f = feather.min(tile_w / 2).min(tile_h / 2).max(1) as f32;
    let max_x = tile_w.min(full_w.saturating_sub(dst_x));
    let max_y = tile_h.min(full_h.saturating_sub(dst_y));

    for dy in 0..max_y {
        let wy = axis_feather(dy, max_y, f, fade_top, fade_bottom);
        let gy = (dst_y + dy) as usize;
        for dx in 0..max_x {
            let wx = axis_feather(dx, max_x, f, fade_left, fade_right);
            let w = (wx * wy).max(1e-4);
            let gx = (dst_x + dx) as usize;
            let pidx = gy * (full_w as usize) + gx;
            let px = tile.get_pixel(dx, dy);
            accum_rgb[pidx * 3] += f32::from(px[0]) * w;
            accum_rgb[pidx * 3 + 1] += f32::from(px[1]) * w;
            accum_rgb[pidx * 3 + 2] += f32::from(px[2]) * w;
            accum_weight[pidx] += w;
        }
    }
}

fn axis_feather(pos: u32, len: u32, feather: f32, fade_start: bool, fade_end: bool) -> f32 {
    if feather <= 1.0 {
        return 1.0;
    }
    let mut weight = 1.0_f32;
    if fade_start && (pos as f32) < feather {
        weight = weight.min(((pos as f32) + 0.5) / feather);
    }
    let dist_end = (len.saturating_sub(1).saturating_sub(pos)) as f32;
    if fade_end && dist_end < feather {
        weight = weight.min((dist_end + 0.5) / feather);
    }
    weight.clamp(0.01, 1.0)
}

pub(crate) fn finalize_accumulated_rgb(
    accum_rgb: &[f32],
    accum_weight: &[f32],
    w: u32,
    h: u32,
) -> RgbImage {
    let mut out = RgbImage::new(w, h);
    for (idx, px) in out.pixels_mut().enumerate() {
        let wt = accum_weight.get(idx).copied().unwrap_or(1.0).max(1e-5);
        let r = (accum_rgb.get(idx * 3).copied().unwrap_or(0.0) / wt).round().clamp(0.0, 255.0) as u8;
        let g = (accum_rgb.get(idx * 3 + 1).copied().unwrap_or(0.0) / wt).round().clamp(0.0, 255.0) as u8;
        let b = (accum_rgb.get(idx * 3 + 2).copied().unwrap_or(0.0) / wt).round().clamp(0.0, 255.0) as u8;
        *px = Rgb([r, g, b]);
    }
    out
}

/// Remaps an image using a normalized coordinate grid `[2, grid_h, grid_w]` in `[-1, 1]`.
pub(crate) fn remap_rgb_with_normalized_grid(
    src: &RgbImage,
    grid: &[f32],
    grid_w: usize,
    grid_h: usize,
) -> AppResult<RgbImage> {
    let expected = 2usize.saturating_mul(grid_w).saturating_mul(grid_h);
    if grid.len() < expected || grid_w < 2 || grid_h < 2 {
        return Err(AppError::Validation("Invalid UVDoc unwarping grid size".into()));
    }
    let plane = grid_w * grid_h;
    let mut min_gx = f32::INFINITY;
    let mut max_gx = f32::NEG_INFINITY;
    let mut min_gy = f32::INFINITY;
    let mut max_gy = f32::NEG_INFINITY;
    for i in 0..plane {
        let gx = grid[i];
        let gy = grid[plane + i];
        if !gx.is_finite() || !gy.is_finite() {
            return Err(AppError::Ai("UVDoc grid contains non-finite coordinates".into()));
        }
        min_gx = min_gx.min(gx);
        max_gx = max_gx.max(gx);
        min_gy = min_gy.min(gy);
        max_gy = max_gy.max(gy);
    }
    if (max_gx - min_gx) < 0.25 || (max_gy - min_gy) < 0.25 {
        return Err(AppError::Ai("UVDoc predicted degenerate warp grid; skipping".into()));
    }

    let (w, h) = src.dimensions();
    let max_sx = (w.saturating_sub(1)) as f32;
    let max_sy = (h.saturating_sub(1)) as f32;
    let mut dst = RgbImage::new(w, h);

    for y in 0..h {
        let gy_f = if h > 1 {
            (y as f32) / max_sy * ((grid_h - 1) as f32)
        } else {
            0.0
        };
        let g_top = (gy_f.floor() as usize).min(grid_h - 1);
        let g_bot = (g_top + 1).min(grid_h - 1);
        let ty = gy_f - (g_top as f32);

        for x in 0..w {
            let gx_f = if w > 1 {
                (x as f32) / max_sx * ((grid_w - 1) as f32)
            } else {
                0.0
            };
            let g_left = (gx_f.floor() as usize).min(grid_w - 1);
            let g_right = (g_left + 1).min(grid_w - 1);
            let tx = gx_f - (g_left as f32);

            let nx = bilerp_grid(grid, g_left, g_right, g_top, g_bot, tx, ty, grid_w, 0);
            let ny = bilerp_grid(grid, g_left, g_right, g_top, g_bot, tx, ty, grid_w, plane);

            let sx = ((nx + 1.0) * 0.5 * max_sx).clamp(0.0, max_sx);
            let sy = ((ny + 1.0) * 0.5 * max_sy).clamp(0.0, max_sy);
            dst.put_pixel(x, y, sample_rgb_bilinear(src, sx, sy));
        }
    }
    Ok(dst)
}

#[allow(clippy::too_many_arguments)]
fn bilerp_grid(
    grid: &[f32],
    l: usize,
    r: usize,
    t: usize,
    b: usize,
    tx: f32,
    ty: f32,
    stride: usize,
    offset: usize,
) -> f32 {
    let tl = grid[offset + t * stride + l];
    let tr = grid[offset + t * stride + r];
    let bl = grid[offset + b * stride + l];
    let br = grid[offset + b * stride + r];
    let top = tl * (1.0 - tx) + tr * tx;
    let bot = bl * (1.0 - tx) + br * tx;
    top * (1.0 - ty) + bot * ty
}

fn sample_rgb_bilinear(src: &RgbImage, sx: f32, sy: f32) -> Rgb<u8> {
    let (w, h) = src.dimensions();
    let x0 = (sx.floor() as u32).min(w.saturating_sub(1));
    let y0 = (sy.floor() as u32).min(h.saturating_sub(1));
    let x1 = (x0 + 1).min(w.saturating_sub(1));
    let y1 = (y0 + 1).min(h.saturating_sub(1));
    let fx = sx - (x0 as f32);
    let fy = sy - (y0 as f32);

    let p00 = src.get_pixel(x0, y0);
    let p10 = src.get_pixel(x1, y0);
    let p01 = src.get_pixel(x0, y1);
    let p11 = src.get_pixel(x1, y1);

    let mut out = [0_u8; 3];
    for c in 0..3 {
        let top = f32::from(p00[c]) * (1.0 - fx) + f32::from(p10[c]) * fx;
        let bot = f32::from(p01[c]) * (1.0 - fx) + f32::from(p11[c]) * fx;
        out[c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
    }
    Rgb(out)
}

fn apply_bilinear_illumination_gains(
    src: &RgbImage,
    gains: &[f32],
    grid_w: u32,
    grid_h: u32,
) -> RgbImage {
    let (w, h) = src.dimensions();
    let mut dst = RgbImage::new(w, h);
    let gw = grid_w.max(1) as usize;
    let gh = grid_h.max(1) as usize;
    for y in 0..h {
        let gy_f = (((y as f32) + 0.5) * (gh as f32) / (h.max(1) as f32) - 0.5)
            .clamp(0.0, (gh.saturating_sub(1)) as f32);
        let y0 = gy_f.floor() as usize;
        let y1 = (y0 + 1).min(gh - 1);
        let fy = gy_f - (y0 as f32);
        for x in 0..w {
            let gx_f = (((x as f32) + 0.5) * (gw as f32) / (w.max(1) as f32) - 0.5)
                .clamp(0.0, (gw.saturating_sub(1)) as f32);
            let x0 = gx_f.floor() as usize;
            let x1 = (x0 + 1).min(gw - 1);
            let fx = gx_f - (x0 as f32);

            let p = src.get_pixel(x, y);
            let mut out = [0_u8; 3];
            for c in 0..3 {
                let g00 = gains.get((y0 * gw + x0) * 3 + c).copied().unwrap_or(1.0);
                let g10 = gains.get((y0 * gw + x1) * 3 + c).copied().unwrap_or(1.0);
                let g01 = gains.get((y1 * gw + x0) * 3 + c).copied().unwrap_or(1.0);
                let g11 = gains.get((y1 * gw + x1) * 3 + c).copied().unwrap_or(1.0);
                let gain = (g00 * (1.0 - fx) + g10 * fx) * (1.0 - fy)
                    + (g01 * (1.0 - fx) + g11 * fx) * fy;
                out[c] = (f32::from(p[c]) * gain).round().clamp(0.0, 255.0) as u8;
            }
            dst.put_pixel(x, y, Rgb(out));
        }
    }
    dst
}

fn platform_system_ort_candidates(lib_name: &str) -> Vec<PathBuf> {
    let _ = lib_name;
    #[cfg(target_os = "linux")]
    {
        vec![
            PathBuf::from(format!("/usr/lib/{lib_name}")),
            PathBuf::from(format!("/usr/lib64/{lib_name}")),
            PathBuf::from(format!("/usr/local/lib/{lib_name}")),
            PathBuf::from(format!("/usr/lib/x86_64-linux-gnu/{lib_name}")),
            PathBuf::from(format!("/usr/lib/aarch64-linux-gnu/{lib_name}")),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            PathBuf::from(format!("/opt/homebrew/lib/{lib_name}")),
            PathBuf::from(format!("/usr/local/lib/{lib_name}")),
        ]
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Computes lowercase SHA-256 hex digest and checks against `expected_hex`.
pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> AppResult<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()).eq_ignore_ascii_case(expected_hex.trim()))
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(char::from(HEX[(b >> 4) as usize]));
        s.push(char::from(HEX[(b & 0x0f) as usize]));
    }
    s
}

fn extract_ort_shared_library(
    archive_path: &Path,
    target_lib: &Path,
    expected_name: &str,
) -> AppResult<()> {
    let name_lower = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let tmp_out = target_lib.with_extension("extract.part");
    if name_lower.contains(".tgz") || name_lower.contains(".tar.gz") {
        let file = std::fs::File::open(archive_path)?;
        let gz = GzDecoder::new(file);
        let mut archive = Archive::new(gz);
        let mut found = false;

        for entry_res in archive.entries()? {
            let mut entry = entry_res?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let path = entry.path()?.into_owned();
            let base = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let size = entry.header().size().unwrap_or(0);
            let is_ort_lib = (base == expected_name
                || base.starts_with(&format!("{expected_name}."))
                || (base.starts_with("libonnxruntime.") && base.ends_with(".dylib")))
                && !base.contains("providers_shared")
                && size > 1_000_000;
            if is_ort_lib {
                let mut out = std::fs::File::create(&tmp_out)?;
                std::io::copy(&mut entry, &mut out)?;
                std::io::Write::flush(&mut out)?;
                found = true;
                break;
            }
        }
        if !found {
            let _ = std::fs::remove_file(&tmp_out);
            return Err(AppError::Ai(
                "Could not locate ONNX Runtime shared library inside .tgz archive".into(),
            ));
        }
    } else {
        let file = std::fs::File::open(archive_path)?;
        let mut zip = ZipArchive::new(file)
            .map_err(|e| AppError::Ai(format!("Invalid ZIP/AAR archive: {e}")))?;
        let mut found = false;
        for i in 0..zip.len() {
            let mut entry = zip
                .by_index(i)
                .map_err(|e| AppError::Ai(format!("Archive read error: {e}")))?;
            if !entry.is_file() {
                continue;
            }
            let inner_name = entry.name().replace('\\', "/");
            let matches_target = if inner_name.contains("jni/") {
                inner_name.ends_with("arm64-v8a/libonnxruntime.so")
            } else {
                inner_name.ends_with(&format!("/{expected_name}")) || inner_name == expected_name
            };
            if matches_target && entry.size() > 1_000_000 {
                let mut out = std::fs::File::create(&tmp_out)?;
                std::io::copy(&mut entry, &mut out)?;
                std::io::Write::flush(&mut out)?;
                found = true;
                break;
            }
        }
        if !found {
            let _ = std::fs::remove_file(&tmp_out);
            return Err(AppError::Ai(
                "Could not locate ONNX Runtime shared library inside ZIP/AAR archive".into(),
            ));
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&tmp_out) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(&tmp_out, perms);
        }
    }
    std::fs::rename(&tmp_out, target_lib)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_feather_blending_reconstructs_exact_2x_gradient() -> AppResult<()> {
        let w = 96_u32;
        let h = 72_u32;
        let mut src = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                src.put_pixel(
                    x,
                    y,
                    Rgb([
                        ((x * 2 + y) % 250) as u8,
                        ((x + y * 3) % 250) as u8,
                        180_u8,
                    ]),
                );
            }
        }

        let windows = compute_tile_windows(w, h, 48, 12);
        assert!(windows.len() >= 4);

        let scale = 2_u32;
        let out_w = w * scale;
        let out_h = h * scale;
        let mut accum_rgb = vec![0.0_f32; (out_w * out_h * 3) as usize];
        let mut accum_w = vec![0.0_f32; (out_w * out_h) as usize];

        for tile in windows {
            let mut tile_out = RgbImage::new(tile.w * scale, tile.h * scale);
            for dy in 0..(tile.h * scale) {
                for dx in 0..(tile.w * scale) {
                    let sx = (tile.x + dx / scale).min(w - 1);
                    let sy = (tile.y + dy / scale).min(h - 1);
                    tile_out.put_pixel(dx, dy, *src.get_pixel(sx, sy));
                }
            }
            accumulate_feathered_tile(
                &tile_out,
                tile.w * scale,
                tile.h * scale,
                tile.x * scale,
                tile.y * scale,
                out_w,
                out_h,
                12 * scale,
                tile.x > 0,
                tile.y > 0,
                tile.x + tile.w < w,
                tile.y + tile.h < h,
                &mut accum_rgb,
                &mut accum_w,
            );
        }

        let stitched = finalize_accumulated_rgb(&accum_rgb, &accum_w, out_w, out_h);
        for y in 0..out_h {
            for x in 0..out_w {
                let got = stitched.get_pixel(x, y);
                let exp = src.get_pixel(x / scale, y / scale);
                assert_eq!(got, exp, "mismatch at ({x},{y})");
            }
        }
        Ok(())
    }

    #[test]
    fn sha256_verification_accepts_valid_and_rejects_corrupt_files() -> AppResult<()> {
        let dir = std::env::temp_dir().join(format!("pindain_sha_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let f = dir.join("sample.bin");
        std::fs::write(&f, b"pindain-onnx-verify")?;

        let mut h = Sha256::new();
        h.update(b"pindain-onnx-verify");
        let digest = hex_lower(&h.finalize());

        assert!(verify_file_sha256(&f, &digest)?);
        assert!(!verify_file_sha256(&f, "0000000000000000000000000000000000000000000000000000000000000000")?);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn magic_pro_gracefully_falls_back_when_runtime_absent() -> AppResult<()> {
        let dir = std::env::temp_dir().join(format!("pindain_ai_fallback_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let svc = AiInferenceService::new(&dir);
        assert!(!svc.engine_status().is_magic_pro_ready());

        let mut img = RgbImage::from_pixel(120, 120, Rgb([235, 235, 235]));
        for x in 20..100 {
            img.put_pixel(x, 60, Rgb([40, 40, 40]));
        }
        let (out, report) = svc.enhance_magic_pro(img, &AppSettings::default());
        assert!(!report.ai_applied);
        assert!(report.fallback_reason.is_some());
        assert!(out.width() >= 120);

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn uvdoc_identity_grid_preserves_image_and_rejects_degenerate_grid() -> AppResult<()> {
        let mut img = RgbImage::new(40, 30);
        for y in 0..30 {
            for x in 0..40 {
                img.put_pixel(x, y, Rgb([(x * 5) as u8, (y * 7) as u8, 200]));
            }
        }
        let gw = 5_usize;
        let gh = 5_usize;
        let mut grid = vec![0.0_f32; 2 * gw * gh];
        for y in 0..gh {
            for x in 0..gw {
                let nx = (x as f32 / (gw - 1) as f32) * 2.0 - 1.0;
                let ny = (y as f32 / (gh - 1) as f32) * 2.0 - 1.0;
                grid[y * gw + x] = nx;
                grid[gw * gh + y * gw + x] = ny;
            }
        }
        let remapped = remap_rgb_with_normalized_grid(&img, &grid, gw, gh)?;
        let center_got = remapped.get_pixel(20, 15);
        let center_exp = img.get_pixel(20, 15);
        assert!((i16::from(center_got[0]) - i16::from(center_exp[0])).abs() <= 2);

        let bad_grid = vec![0.0_f32; 2 * gw * gh];
        assert!(remap_rgb_with_normalized_grid(&img, &bad_grid, gw, gh).is_err());
        Ok(())
    }

    #[test]
    fn ocr_row_clustering_keeps_same_line_columns_left_to_right() {
        let boxes = vec![
            OcrTextBox { x0: 120.0, y0: 98.0, x1: 260.0, y1: 110.0, score: 0.9 },
            OcrTextBox { x0: 46.0, y0: 99.0, x1: 112.0, y1: 111.0, score: 0.9 },
            OcrTextBox { x0: 46.0, y0: 130.0, x1: 200.0, y1: 142.0, score: 0.9 },
        ];
        let rows = group_ocr_boxes_into_rows(&boxes);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0].x0, 46.0);
        assert_eq!(rows[0][1].x0, 120.0);
        assert_eq!(rows[1][0].y0, 130.0);
    }

    #[test]
    fn ocr_ctc_decode_collapses_blanks_and_repeats() {
        let dict: Vec<&str> = LATIN_DICT_RAW.lines().collect();
        let a_idx = dict.iter().position(|&c| c == "A").map(|i| i + 1).unwrap_or(1);
        let i_idx = dict.iter().position(|&c| c == "I").map(|i| i + 1).unwrap_or(2);
        let space_idx = dict.len() + 1;
        let num_cls = dict.len() + 2;
        let seq = [a_idx, a_idx, 0, i_idx, space_idx, a_idx];
        let mut probs = vec![0.0_f32; seq.len() * num_cls];
        for (t, &cls) in seq.iter().enumerate() {
            probs[t * num_cls + cls] = 0.95;
        }
        let (decoded, conf) = ctc_decode_latin(&probs, seq.len(), num_cls, &dict);
        assert_eq!(decoded, "AI A");
        assert!(conf > 0.9);
    }
}
