//! End-to-end integration tests for PindainApp storage, image pipeline, OCR, PDF export, and restart durability.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use image::{DynamicImage, GenericImageView, Rgb, RgbImage};
use pindain_app::models::document::ROOT_FOLDER_ID;
use pindain_app::models::{
    ApiEndpointMap, ApiEnvironment, AppError, AppResult, DocumentPage, DownloadItem,
    DownloadStatus, ExportFormat, FilterPreset, LocaleId, QuadPoints, SelectionRect, SortOrder,
};
use pindain_app::services::platform::HostFuture;
use pindain_app::services::{
    AppServices, CamScannerProtocolClient, OcrService, PlatformHost, PlatformKind,
    PureRustImageProcessor, StorageRepository,
};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn create(label: &str) -> AppResult<Self> {
        let dir = std::env::temp_dir().join(format!("pindain_{label}_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct MockPlatformHost {
    data_dir: PathBuf,
    export_dir: PathBuf,
    locale: LocaleId,
    clipboard: Mutex<String>,
}

impl MockPlatformHost {
    fn new(data_dir: PathBuf, export_dir: PathBuf, locale: LocaleId) -> Self {
        Self {
            data_dir,
            export_dir,
            locale,
            clipboard: Mutex::new(String::new()),
        }
    }
}

impl PlatformHost for MockPlatformHost {
    fn kind(&self) -> PlatformKind {
        PlatformKind::Linux
    }

    fn app_data_dir(&self) -> AppResult<PathBuf> {
        std::fs::create_dir_all(&self.data_dir)?;
        Ok(self.data_dir.clone())
    }

    fn default_export_dir(&self) -> AppResult<PathBuf> {
        std::fs::create_dir_all(&self.export_dir)?;
        Ok(self.export_dir.clone())
    }

    fn system_locale(&self) -> LocaleId {
        self.locale
    }

    fn has_capture_permission(&self) -> bool {
        true
    }

    fn pick_image_files(&self) -> HostFuture<'_, Vec<PathBuf>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn pick_export_directory(&self) -> HostFuture<'_, Option<PathBuf>> {
        let dir = self.export_dir.clone();
        Box::pin(async move { Ok(Some(dir)) })
    }

    fn capture_source_image(&self) -> HostFuture<'_, Option<Vec<u8>>> {
        Box::pin(async { Ok(None) })
    }

    fn write_clipboard_text(&self, text: &str) -> AppResult<()> {
        let mut guard = self
            .clipboard
            .lock()
            .map_err(|_| AppError::Validation("Clipboard mutex poisoned".into()))?;
        *guard = text.to_string();
        Ok(())
    }

    fn open_external_url(&self, _url: &str) -> AppResult<()> {
        Ok(())
    }

    fn reveal_in_file_manager(&self, _path: &Path) -> AppResult<()> {
        Ok(())
    }
}

#[tokio::test]
async fn end_to_end_scan_ocr_transform_pdf_and_restart_persistence() -> AppResult<()> {
    let temp = TempDirGuard::create("e2e_pipeline")?;
    let data_dir = temp.path().join("app_data");
    let export_dir = temp.path().join("exports");
    std::fs::create_dir_all(&export_dir)?;

    let host = Arc::new(MockPlatformHost::new(
        data_dir.clone(),
        export_dir.clone(),
        LocaleId::IdId,
    ));

    // 1. Fresh bootstrap & initial seed verification
    let (services, mut state) = AppServices::bootstrap_with_host_and_dir(host.clone(), data_dir.clone())?;
    assert_eq!(state.folders.len(), 1);
    assert_eq!(state.folders[0].id, ROOT_FOLDER_ID);
    assert_eq!(state.settings.locale, LocaleId::IdId);
    assert!(state.settings.device_id.starts_with("PC_"));
    assert!(state.settings.device_id.ends_with("_Linuxstore"));
    assert_eq!(state.quota.ocr_balance, 999);
    assert!(state.quota.ocr_free);

    // 2. Folder creation & rename
    let folders = services.create_folder("Receipts")?;
    assert_eq!(folders.len(), 2);
    let custom_folder = folders
        .iter()
        .find(|f| f.id != ROOT_FOLDER_ID)
        .ok_or_else(|| AppError::NotFound("Created folder missing".into()))?
        .clone();
    services
        .storage
        .rename_folder(&custom_folder.id, "Invoices & Receipts")?;
    let renamed_folders = services.storage.list_folders()?;
    assert!(renamed_folders
        .iter()
        .any(|f| f.id == custom_folder.id && f.name == "Invoices & Receipts"));

    // 3. Import image file from disk & verify artifacts on disk
    let sample_path = temp.path().join("sample_invoice.png");
    let sample_png = PureRustImageProcessor::generate_sample_scan_png(360, 480)?;
    std::fs::write(&sample_path, &sample_png)?;

    let (mut doc1, mut page1, _imported_bytes) =
        services.import_image_file(&sample_path, &custom_folder.id)?;
    assert_eq!(doc1.title, "sample_invoice");
    assert_eq!(doc1.folder_id, custom_folder.id);
    assert_eq!(doc1.page_count, 1);
    assert!(Path::new(&page1.source_path).exists());
    if let Some(ref thumb) = doc1.thumbnail_path {
        assert!(Path::new(thumb).exists());
    } else {
        return Err(AppError::Validation("Missing generated thumbnail".into()));
    }

    // 4. Capture-crop workflow from raw RGBA/PNG buffer
    let capture_src = PureRustImageProcessor::generate_sample_scan_png(500, 400)?;
    let rect = SelectionRect {
        x: 40.0,
        y: 50.0,
        width: 180.0,
        height: 240.0,
        ..Default::default()
    };
    let (doc_crop, page_crop, cropped_bytes) =
        services.import_cropped_capture(&capture_src, &rect, &custom_folder.id)?;
    let cropped_dims = image::load_from_memory(&cropped_bytes)?.dimensions();
    assert_eq!(cropped_dims, (180, 240));
    assert_eq!(doc_crop.folder_id, custom_folder.id);

    // 5. Enhance page across every filter preset & verify 90-degree rotation
    for preset in [
        FilterPreset::Original,
        FilterPreset::CamScannerCrisp,
        FilterPreset::AutoEnhance,
        FilterPreset::MagicColor,
        FilterPreset::Grayscale,
        FilterPreset::BlackAndWhite,
    ] {
        let out_bytes = services.apply_page_transform(&mut page1, 90, preset)?;
        let dims = image::load_from_memory(&out_bytes)?.dimensions();
        assert_eq!(dims, (480, 360));
        assert_eq!(page1.filter_mode, preset);
        assert_eq!(page1.rotation_deg, 90);
    }
    let proc_path = page1
        .processed_path
        .as_ref()
        .ok_or_else(|| AppError::Validation("Expected processed_path after transform".into()))?;
    assert!(Path::new(proc_path).exists());

    // 6. Run OCR service cleanly (returns extracted text when OCR pack/tesseract present, else empty without polluting editor) & persist edit
    let latest_bytes = services.read_page_bytes(&page1)?;
    let _ocr_resp = services.run_ocr(&latest_bytes, &state.settings).await?;

    let edited_ocr = "Invoice #INV-2026\nTotal: Rp 150.000";
    services
        .storage
        .update_page_ocr_text(&page1.id, &doc1.id, edited_ocr)?;

    // Also test host clipboard write contract
    services.host.write_clipboard_text(edited_ocr)?;
    let clip_contents = host
        .clipboard
        .lock()
        .map_err(|_| AppError::Validation("Clipboard mutex poisoned".into()))?
        .clone();
    assert_eq!(clip_contents, edited_ocr);

    // 7. Attach a second page to doc1 & verify upsert_document preserves child pages
    let second_page = DocumentPage {
        id: uuid::Uuid::new_v4().to_string(),
        document_id: doc1.id.clone(),
        order_index: 1,
        source_path: page_crop.source_path.clone(),
        processed_path: None,
        filter_mode: FilterPreset::Original,
        rotation_deg: 0,
        crop_quad: QuadPoints::default(),
        ocr_text: "Page 2".to_string(),
    };
    services.storage.upsert_page(&second_page)?;
    doc1.page_count = 2;
    services.storage.upsert_document(&doc1)?;

    let doc1_pages = services.storage.list_pages(&doc1.id)?;
    assert_eq!(doc1_pages.len(), 2);

    // 8. Export multi-page PDF & verify valid lopdf /Image XObject embedding
    let (pdf_path, pdf_bytes) =
        services.export_document_pdf(&doc1.id, &export_dir, "Invoice_Bundle")?;
    assert!(pdf_path.ends_with("Invoice_Bundle.pdf"));
    assert!(pdf_bytes > 0);

    let loaded_pdf = lopdf::Document::load(&pdf_path)
        .map_err(|e| AppError::Pdf(format!("Failed loading exported PDF: {e}")))?;
    assert_eq!(loaded_pdf.get_pages().len(), 2);
    let image_xobject_count = loaded_pdf
        .objects
        .values()
        .filter(|obj| {
            obj.as_stream()
                .ok()
                .and_then(|s| s.dict.get(b"Subtype").ok())
                .and_then(|o| o.as_name().ok())
                == Some(b"Image")
        })
        .count();
    assert_eq!(image_xobject_count, 2);

    let job = DownloadItem {
        down_id: 1001,
        file_name: "Invoice_Bundle.pdf".to_string(),
        total_bytes: pdf_bytes,
        offset_bytes: pdf_bytes,
        speed_bytes_per_sec: pdf_bytes,
        target_path: Some(pdf_path.to_string_lossy().into_owned()),
        status: DownloadStatus::Done,
        error_message: None,
    };
    services.storage.record_export_job(&job)?;
    assert_eq!(services.storage.list_export_jobs()?.len(), 1);

    // 9. Document copy, move & folder deletion resilience (documents move to root, never cascade-lost)
    let copied_doc = services.storage.copy_document(&doc1.id, ROOT_FOLDER_ID)?;
    assert_eq!(copied_doc.folder_id, ROOT_FOLDER_ID);
    services
        .storage
        .move_document(&doc_crop.id, ROOT_FOLDER_ID)?;
    services.storage.delete_folder(&custom_folder.id)?;

    let docs_after_folder_delete = services.storage.list_documents(None, SortOrder::CreateDesc)?;
    assert_eq!(docs_after_folder_delete.len(), 3);
    assert!(docs_after_folder_delete
        .iter()
        .any(|d| d.id == doc1.id && d.folder_id == ROOT_FOLDER_ID));

    // 10. Persist modified settings & re-bootstrap cleanly to confirm durability across restart
    state.settings.locale = LocaleId::EnUs;
    state.settings.sort_order = SortOrder::NameAsc;
    services.storage.save_settings(&state.settings)?;
    drop(services);

    let (_services2, state2) =
        AppServices::bootstrap_with_host_and_dir(host, data_dir)?;
    assert_eq!(state2.settings.locale, LocaleId::EnUs);
    assert_eq!(state2.settings.sort_order, SortOrder::NameAsc);
    assert_eq!(state2.documents.len(), 3);
    assert_eq!(state2.downloads.len(), 1);
    assert_eq!(state2.downloads[0].file_name, "Invoice_Bundle.pdf");

    // Verify sorting (`NameAsc`) places `Capture_...` before `sample_invoice`
    assert!(state2.documents[0].title.as_str() < "sample_invoice");

    let reloaded_pages = _services2.storage.list_pages(&doc1.id)?;
    assert_eq!(reloaded_pages.len(), 2);
    assert_eq!(reloaded_pages[0].ocr_text, edited_ocr);
    assert_eq!(reloaded_pages[0].rotation_deg, 90);
    assert_eq!(reloaded_pages[0].filter_mode, FilterPreset::BlackAndWhite);

    Ok(())
}

#[tokio::test]
async fn protocol_client_offline_and_environment_profiles() -> AppResult<()> {
    let client = CamScannerProtocolClient::new(
        ApiEndpointMap::for_environment(ApiEnvironment::OfflineLocal),
        true,
    )?;

    client.register_device("PC_test_Linuxstore").await?;

    let quota = client.query_quota("PC_test_Linuxstore", None).await?;
    assert_eq!(quota.ocr_balance, 999);
    assert!(quota.is_vip);
    assert!(quota.ocr_free);

    let ocr = client
        .recognize_image_base64("YWJjZA==", "PC_test_Linuxstore", None)
        .await?;
    let plain = ocr.to_plain_text();
    assert!(plain.contains("[Local Offline Mode]"));

    let online = ApiEndpointMap::for_environment(ApiEnvironment::Online);
    assert!(online.oapi.starts_with("https://open.camscanner.com"));
    let sandbox = ApiEndpointMap::for_environment(ApiEnvironment::Test);
    assert!(sandbox.oapi.starts_with("https://open-sandbox.camscanner.com"));

    Ok(())
}

#[tokio::test]
async fn auto_crop_shadowed_notebook_import_and_format_matched_exports() -> AppResult<()> {
    let temp = TempDirGuard::create("auto_scan_formats")?;
    let data_dir = temp.path().join("app_data");
    let export_dir = temp.path().join("exports");
    std::fs::create_dir_all(&export_dir)?;

    let host = Arc::new(MockPlatformHost::new(
        data_dir.clone(),
        export_dir.clone(),
        LocaleId::IdId,
    ));
    let (services, _state) =
        AppServices::bootstrap_with_host_and_dir(host, data_dir)?;

    // Build a realistic shadowed notebook photo inside a dark desk border (700x520).
    let (w, h) = (700u32, 520u32);
    let mut photo = RgbImage::from_pixel(w, h, Rgb([12, 14, 18]));
    for y in 42..478 {
        let ty = (y - 42) as f32 / 436.0;
        let x0 = (44.0 + (36.0 - 44.0) * ty).round() as u32;
        let x1 = (648.0 + (660.0 - 648.0) * ty).round() as u32;
        for x in x0..=x1 {
            let dx = (x as f32 - 260.0) / 420.0;
            let dy = (y as f32 - 240.0) / 280.0;
            let shade = (200.0 - (dx * dx + dy * dy) * 90.0).clamp(72.0, 205.0);
            photo.put_pixel(x, y, Rgb([(shade * 0.90) as u8, (shade * 0.95) as u8, shade as u8]));
        }
        if y > 70 && y % 28 == 0 {
            for x in (x0 + 16)..x1.saturating_sub(16) {
                let c = photo.get_pixel(x, y).0;
                photo.put_pixel(x, y, Rgb([c[0] / 2, c[1] / 2, c[2] / 2]));
            }
        }
        if y > 80 && y % 28 == 16 && y < 440 {
            for x in (x0 + 60)..x1.saturating_sub(60) {
                if (x / 8) % 3 != 0 {
                    photo.put_pixel(x, y, Rgb([20, 24, 34]));
                }
            }
        }
    }
    let photo_path = temp.path().join("tugas_kertas.jpg");
    DynamicImage::ImageRgb8(photo).save(&photo_path)?;

    let (doc, page, scan_bytes) = services.import_image_file(&photo_path, ROOT_FOLDER_ID)?;
    assert_eq!(page.filter_mode, FilterPreset::MagicColor);
    assert!(!PureRustImageProcessor::is_full_frame_quad(&page.crop_quad));

    let scan_rgb = image::load_from_memory(&scan_bytes)?.to_rgb8();
    let (sw, sh) = scan_rgb.dimensions();
    assert!(sw > sh && sw >= 1000 && sh >= 650);
    assert!(page.crop_quad.top_left.x > 0.04 && page.crop_quad.top_right.x < 0.96);
    assert!(page.crop_quad.top_left.y > 0.04 && page.crop_quad.bottom_left.y < 0.96);
    let white_ratio = scan_rgb
        .pixels()
        .filter(|p| p[0] >= 248 && p[1] >= 248 && p[2] >= 248)
        .count()
        * 100
        / (usize::try_from(sw * sh).unwrap_or(1));
    assert!(white_ratio >= 65);

    // 1. Export photo-matched PDF (landscape paper aspect should produce landscape MediaBox)
    let (pdf_match_path, pdf_match_len) = services.export_document(
        &doc.id,
        &export_dir,
        "Tugas_Match",
        ExportFormat::PdfMatchPhoto,
    )?;
    assert!(pdf_match_path.ends_with("Tugas_Match.pdf"));
    assert!(pdf_match_len > 0);
    let loaded_match = lopdf::Document::load(&pdf_match_path)
        .map_err(|e| AppError::Pdf(format!("load matched pdf failed: {e}")))?;
    let first_page_id = *loaded_match
        .get_pages()
        .values()
        .next()
        .ok_or_else(|| AppError::Pdf("Missing PDF page".into()))?;
    let media_box = loaded_match
        .get_dictionary(first_page_id)
        .and_then(|d| d.get(b"MediaBox"))
        .and_then(|o| o.as_array())
        .map_err(|e| AppError::Pdf(format!("Missing MediaBox: {e}")))?;
    let mb_w = media_box[2]
        .as_float()
        .map_err(|e| AppError::Pdf(format!("MediaBox w invalid: {e}")))?;
    let mb_h = media_box[3]
        .as_float()
        .map_err(|e| AppError::Pdf(format!("MediaBox h invalid: {e}")))?;
    assert!(mb_w > mb_h);

    // 2. Export JPG scan preserving exact cropped paper pixel dimensions
    let (jpg_path, jpg_len) =
        services.export_document(&doc.id, &export_dir, "Tugas_Scan", ExportFormat::ImageJpg)?;
    assert!(jpg_path.ends_with("Tugas_Scan.jpg"));
    assert!(jpg_len > 0);
    let jpg_dims = image::open(&jpg_path)?.dimensions();
    assert_eq!(jpg_dims, (sw, sh));

    // 3. Export PNG scan preserving exact cropped paper pixel dimensions
    let (png_path, png_len) =
        services.export_document(&doc.id, &export_dir, "Tugas_Scan", ExportFormat::ImagePng)?;
    assert!(png_path.ends_with("Tugas_Scan.png"));
    assert!(png_len > 0);
    let png_dims = image::open(&png_path)?.dimensions();
    assert_eq!(png_dims, (sw, sh));

    // 4. Export Word (.docx) document embedding scan & optional OCR paragraphs
    services
        .storage
        .update_page_ocr_text(&page.id, &doc.id, "Judul Dokumen\nBaris isi pertama")?;
    let (docx_path, docx_len) = services.export_document(
        &doc.id,
        &export_dir,
        "Tugas_Word",
        ExportFormat::DocxDocument,
    )?;
    assert!(docx_path.ends_with("Tugas_Word.docx"));
    assert!(docx_len > 500 && docx_path.exists());

    Ok(())
}

#[test]
fn magic_pro_fallback_and_legacy_settings_migration_work_seamlessly() -> AppResult<()> {
    let temp = TempDirGuard::create("magic_pro_e2e")?;
    let data_dir = temp.path().join("data");
    let export_dir = temp.path().join("exports");
    std::fs::create_dir_all(&data_dir)?;

    // Write legacy settings.json without AI fields to ensure backwards compatibility.
    let legacy_json = serde_json::json!({
        "save_path": export_dir.to_string_lossy(),
        "locale": "IdId",
        "device_id": "Linuxstore_test123",
        "token": null,
        "is_domestic": false,
        "ocr_balance": 0,
        "auth_status": true,
        "sort_order": "CreateDesc",
        "api_env": "OfflineLocal",
        "endpoints": ApiEndpointMap::local_default(),
        "offline_mode": true
    });
    std::fs::write(
        data_dir.join("settings.json"),
        serde_json::to_string_pretty(&legacy_json)?,
    )?;

    let host = Arc::new(MockPlatformHost::new(
        data_dir.clone(),
        export_dir.clone(),
        LocaleId::IdId,
    ));
    let (services, state) = AppServices::bootstrap_with_host_and_dir(host, data_dir.clone())?;
    assert!(!state.settings.ai_prefer_default);
    assert!(state.settings.ai_enable_unwarp);
    assert!(state.settings.ai_enable_shadow_ai);
    assert!(!state.settings.ai_enable_deblur);
    assert_eq!(state.settings.ai_threads, 0);
    assert!(!state.ai_status.is_magic_pro_ready());

    // Reject forged/corrupted local .onnx import safely without panicking.
    let fake_onnx = temp.path().join("corrupt_span.onnx");
    std::fs::write(&fake_onnx, b"corrupted onnx bytes")?;
    assert!(services
        .ai_runtime
        .import_local_model(&fake_onnx, pindain_app::models::AiModelId::Span2xText)
        .is_err());

    // Create sample notebook page and transform with Magic Pro while AI runtime is uninstalled.
    let mut sheet = RgbImage::from_pixel(540, 720, Rgb([215, 218, 222]));
    for y in (80..640).step_by(28) {
        for x in 40..500 {
            sheet.put_pixel(x, y, Rgb([35, 38, 42]));
        }
    }
    let photo_path = temp.path().join("catatan.png");
    DynamicImage::ImageRgb8(sheet).save(&photo_path)?;
    let (doc, mut page, _) = services.import_image_file(&photo_path, ROOT_FOLDER_ID)?;

    let quad = page.crop_quad;
    let (enhanced_bytes, report_opt) = services.apply_page_transform_with_settings(
        &mut page,
        0,
        quad,
        FilterPreset::AiMagicPro,
        &state.settings,
    )?;
    assert_eq!(page.filter_mode, FilterPreset::AiMagicPro);
    let report = report_opt.ok_or_else(|| AppError::Ai("Missing AI report".into()))?;
    assert!(!report.ai_applied);
    assert!(report.fallback_reason.is_some());

    let out_rgb = image::load_from_memory(&enhanced_bytes)?.to_rgb8();
    let white_count = out_rgb
        .pixels()
        .filter(|p| p[0] >= 245 && p[1] >= 245 && p[2] >= 245)
        .count();
    let total = usize::try_from(out_rgb.width() * out_rgb.height()).unwrap_or(1);
    assert!(white_count * 100 / total >= 60);

    let (pdf_path, pdf_len) = services.export_document(
        &doc.id,
        &export_dir,
        "Catatan_MagicPro",
        ExportFormat::PdfMatchPhoto,
    )?;
    assert!(pdf_path.exists() && pdf_len > 0);

    Ok(())
}
