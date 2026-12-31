//! Application state definitions and pure state transition methods.

use chrono::Utc;

use crate::models::document::ROOT_FOLDER_ID;
use crate::models::{
    AiEngineStatus, AiInferenceReport, AppSettings, ClipType, Document, DocumentId, DocumentPage,
    DownloadItem, DownloadStatus, ExportFormat, FilterPreset, Folder, FolderId, LocaleId,
    LocaleStrings, OcrParagraphResponse, OcrQuotaStatus, QuadPoints, SavePathDraft, SelectionRect,
    SortOrder, ToastKind,
};

/// Top-level route corresponding to the CamScanner views mapped in `SPECIFICATION.md`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AppRoute {
    /// Recent documents and folder workspace (`520px` compact <-> `1280px` expanded).
    #[default]
    Workspace,
    /// Home Quick-OCR launcher (`1024x768`, drag-and-drop + Screenshot/Local buttons).
    HomeLauncher,
    /// Full-screen / canvas region capture & crop overlay (`clip.html`).
    CaptureCanvas,
    /// Split-view OCR & document enhancement studio (`resultWindow.html`).
    ResultStudio,
    /// Folder hierarchy / My Files view (`File` tab on Mobile & Web).
    Folders,
    /// PDF & scan conversion tools hub (`Alat` tab on Mobile & Web/Desktop).
    Tools,
    /// Application preferences, profile & endpoint settings (`Saya` tab on Mobile).
    Settings,
}

/// Workspace document listing presentation on Desktop/Web.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceViewMode {
    #[default]
    List,
    Grid,
}

/// Responsive layout mode derived from window width or target platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewportMode {
    /// Compact desktop drawer (`520px` width from `main2.js`).
    Compact520,
    /// Full desktop studio (`1280px` width from `maxSize-window`).
    #[default]
    Expanded1280,
    /// Mobile Android / iOS touch layout (`< 768px`).
    Mobile,
}

/// Active modal overlay state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ModalState {
    #[default]
    None,
    /// Save path selector modal (`528x300` from `savePath/index.html`).
    SavePath(SavePathDraft),
    /// Download/export progress modal (`558x228` from `download/index.html`).
    DownloadProgress { active_down_id: u64 },
    /// Screen recording / camera permission guide (`auth.html`).
    PermissionGuide,
    /// Login or Premium upgrade prompt (`common.js` `showMessageBox`).
    QuotaGate { is_logged_in: bool },
    /// Guided setup prompt when invoking `Magic Pro` before offline ONNX Core AI is installed.
    AiSetupPrompt { pending_rotation_deg: u16 },
}

/// Transient toast notification matching `toast.css` and `resultWindow.html`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastBanner {
    pub kind: ToastKind,
    pub title: String,
    pub message: String,
}

/// Active OCR / preview session for the Split-View Result Studio.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ActiveOcrSession {
    pub document_id: Option<DocumentId>,
    pub page_id: Option<String>,
    pub clip_type: ClipType,
    pub image_base64: Option<String>,
    pub preview_data_url: Option<String>,
    pub orig_preview_data_url: Option<String>,
    pub orig_dimensions: (u32, u32),
    pub processed_dimensions: (u32, u32),
    pub crop_quad: QuadPoints,
    pub crop_editing: bool,
    pub active_corner_idx: Option<usize>,
    pub capture_source_png: Option<Vec<u8>>,
    pub capture_preview_url: Option<String>,
    pub is_loading: bool,
    pub ocr_result: OcrParagraphResponse,
    pub editable_text: String,
    pub selection: SelectionRect,
    pub rotation_deg: u16,
    pub filter: FilterPreset,
    pub last_ai_report: Option<AiInferenceReport>,
}

/// Root reactive state container shared across Dioxus components.
#[derive(Debug, Clone, PartialEq)]
pub struct AppState {
    pub route: AppRoute,
    pub viewport: ViewportMode,
    pub settings: AppSettings,
    pub ai_status: AiEngineStatus,
    pub quota: OcrQuotaStatus,
    pub folders: Vec<Folder>,
    pub active_folder_id: FolderId,
    pub documents: Vec<Document>,
    pub selected_document_id: Option<DocumentId>,
    pub active_pages: Vec<DocumentPage>,
    pub downloads: Vec<DownloadItem>,
    pub modal: ModalState,
    pub toast: Option<ToastBanner>,
    pub copy_pill_visible: bool,
    pub drag_over_active: bool,
    pub dialog_locked: bool,
    pub ocr_session: ActiveOcrSession,
    pub search_query: String,
    pub workspace_view_mode: WorkspaceViewMode,
    pub selected_doc_ids: Vec<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            route: AppRoute::Workspace,
            viewport: ViewportMode::Expanded1280,
            settings: AppSettings::default(),
            ai_status: AiEngineStatus::default(),
            quota: OcrQuotaStatus::default(),
            folders: Vec::new(),
            active_folder_id: ROOT_FOLDER_ID.to_string(),
            documents: Vec::new(),
            selected_document_id: None,
            active_pages: Vec::new(),
            downloads: Vec::new(),
            modal: ModalState::None,
            toast: None,
            copy_pill_visible: false,
            drag_over_active: false,
            dialog_locked: false,
            ocr_session: ActiveOcrSession::default(),
            search_query: String::new(),
            workspace_view_mode: WorkspaceViewMode::List,
            selected_doc_ids: Vec::new(),
        }
    }
}

impl AppState {
    /// Returns the active localized UI strings.
    pub fn strings(&self) -> LocaleStrings {
        self.settings.locale.strings()
    }

    /// Switches UI locale cleanly.
    pub fn set_locale(&mut self, locale: LocaleId) {
        self.settings.locale = locale;
    }

    /// Toggles selection state of a document checkbox cleanly.
    pub fn toggle_doc_selected(&mut self, doc_id: &str) {
        if let Some(pos) = self.selected_doc_ids.iter().position(|id| id == doc_id) {
            self.selected_doc_ids.remove(pos);
        } else {
            self.selected_doc_ids.push(doc_id.to_string());
        }
    }

    /// Toggles desktop compact (`520px`) vs expanded (`1280px`) viewport mode.
    pub fn toggle_desktop_compact(&mut self) {
        self.viewport = match self.viewport {
            ViewportMode::Compact520 => ViewportMode::Expanded1280,
            ViewportMode::Expanded1280 => ViewportMode::Compact520,
            ViewportMode::Mobile => ViewportMode::Mobile,
        };
    }

    /// Navigates to a route and updates modal lock cleanly.
    pub fn navigate(&mut self, route: AppRoute) {
        self.route = route;
    }

    /// Opens the Save Path modal (`savePath/index.html` flow) for a target document.
    pub fn open_save_path_modal(
        &mut self,
        origin_platform: &str,
        document_id: Option<String>,
        file_name: &str,
    ) {
        self.open_save_path_modal_with_format(
            origin_platform,
            document_id,
            file_name,
            ExportFormat::PdfMatchPhoto,
        );
    }

    /// Opens the Save Path modal pre-selected with an explicit `ExportFormat`.
    pub fn open_save_path_modal_with_format(
        &mut self,
        origin_platform: &str,
        document_id: Option<String>,
        file_name: &str,
        export_format: ExportFormat,
    ) {
        self.dialog_locked = true;
        self.modal = ModalState::SavePath(SavePathDraft {
            origin_platform: origin_platform.to_string(),
            document_id,
            file_name: export_format.with_matching_extension(file_name),
            selected_directory: self.settings.save_path.clone(),
            export_format,
        });
    }

    /// Closes any active modal and releases the global shortcut dialog lock.
    pub fn close_modal(&mut self) {
        self.modal = ModalState::None;
        self.dialog_locked = false;
    }

    /// Starts tracking a new export/download item and transitions to the progress modal.
    pub fn begin_download(&mut self, down_id: u64, file_name: String, total_bytes: u64) {
        self.downloads.push(DownloadItem {
            down_id,
            file_name,
            total_bytes,
            offset_bytes: 0,
            speed_bytes_per_sec: 0,
            target_path: None,
            status: DownloadStatus::Ready,
            error_message: None,
        });
        self.dialog_locked = true;
        self.modal = ModalState::DownloadProgress {
            active_down_id: down_id,
        };
    }

    /// Returns filtered & sorted documents for the current folder and search query.
    pub fn visible_documents(&self) -> Vec<Document> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut docs: Vec<Document> = self
            .documents
            .iter()
            .filter(|d| {
                (self.active_folder_id == ROOT_FOLDER_ID || d.folder_id == self.active_folder_id)
                    && (q.is_empty() || d.title.to_ascii_lowercase().contains(&q))
            })
            .cloned()
            .collect();

        match self.settings.sort_order {
            SortOrder::CreateDesc => docs.sort_by_key(|a| std::cmp::Reverse(a.created_at)),
            SortOrder::CreateAsc => docs.sort_by_key(|a| a.created_at),
            SortOrder::NameDesc => docs.sort_by(|a, b| b.title.cmp(&a.title)),
            SortOrder::NameAsc => docs.sort_by(|a, b| a.title.cmp(&b.title)),
            SortOrder::UpdateDesc => docs.sort_by_key(|a| std::cmp::Reverse(a.updated_at)),
            SortOrder::UpdateAsc => docs.sort_by_key(|a| a.updated_at),
        }
        docs
    }

    /// Deterministic mock workspace dataset for Phase 3 UI visual parity verification.
    pub fn seeded_mock(is_mobile: bool) -> Self {
        let now = Utc::now();
        let folders = vec![
            Folder {
                id: ROOT_FOLDER_ID.to_string(),
                parent_id: None,
                name: "All Documents".to_string(),
                created_at: now,
                updated_at: now,
            },
            Folder {
                id: "fld-invoices".to_string(),
                parent_id: Some(ROOT_FOLDER_ID.to_string()),
                name: "Invoices & Receipts".to_string(),
                created_at: now,
                updated_at: now,
            },
            Folder {
                id: "fld-contracts".to_string(),
                parent_id: Some(ROOT_FOLDER_ID.to_string()),
                name: "Contracts".to_string(),
                created_at: now,
                updated_at: now,
            },
        ];

        let documents = vec![
            Document {
                id: "doc-001".to_string(),
                folder_id: "fld-invoices".to_string(),
                title: "Scan_20261230_Invoice_A1.pdf".to_string(),
                tags: vec!["Invoice".to_string(), "OCR".to_string()],
                page_count: 3,
                thumbnail_path: None,
                created_at: now,
                updated_at: now,
            },
            Document {
                id: "doc-002".to_string(),
                folder_id: "fld-contracts".to_string(),
                title: "Contract_NDA_Signed.pdf".to_string(),
                tags: vec!["Legal".to_string()],
                page_count: 5,
                thumbnail_path: None,
                created_at: now,
                updated_at: now,
            },
            Document {
                id: "doc-003".to_string(),
                folder_id: ROOT_FOLDER_ID.to_string(),
                title: "Screenshot_OCR_Notes.png".to_string(),
                tags: vec!["Notes".to_string()],
                page_count: 1,
                thumbnail_path: None,
                created_at: now,
                updated_at: now,
            },
        ];

        let active_pages = vec![DocumentPage {
            id: "page-001".to_string(),
            document_id: "doc-001".to_string(),
            order_index: 0,
            source_path: String::new(),
            processed_path: None,
            filter_mode: FilterPreset::AutoEnhance,
            rotation_deg: 0,
            crop_quad: QuadPoints::default(),
            ocr_text: "Sample recognized document paragraph.\nClean-room PindainApp parity preview."
                .to_string(),
        }];

        Self {
            viewport: if is_mobile {
                ViewportMode::Mobile
            } else {
                ViewportMode::Expanded1280
            },
            folders,
            documents,
            selected_document_id: Some("doc-001".to_string()),
            active_pages,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_seed_provides_workspace_documents_and_folders() {
        let desktop = AppState::seeded_mock(false);
        assert_eq!(desktop.viewport, ViewportMode::Expanded1280);
        assert_eq!(desktop.folders.len(), 3);
        assert_eq!(desktop.visible_documents().len(), 3);

        let mobile = AppState::seeded_mock(true);
        assert_eq!(mobile.viewport, ViewportMode::Mobile);
    }

    #[test]
    fn toggle_desktop_compact_switches_between_520_and_1280() {
        let mut st = AppState::seeded_mock(false);
        st.toggle_desktop_compact();
        assert_eq!(st.viewport, ViewportMode::Compact520);
        st.toggle_desktop_compact();
        assert_eq!(st.viewport, ViewportMode::Expanded1280);
    }

    #[test]
    fn selection_rect_enforces_3px_threshold_and_reverse_drag() {
        let mut rect = SelectionRect {
            start_x: 100.0,
            start_y: 120.0,
            ..Default::default()
        };
        rect.update_drag(102.0, 122.0);
        assert!(!rect.is_valid_selection());

        rect.update_drag(40.0, 50.0);
        assert!(rect.is_valid_selection());
        assert_eq!(rect.x, 40.0);
        assert_eq!(rect.y, 50.0);
        assert_eq!(rect.width, 60.0);
        assert_eq!(rect.height, 70.0);
    }

    #[test]
    fn modal_save_path_and_download_lock_cycle() {
        let mut st = AppState::seeded_mock(false);
        assert!(!st.dialog_locked);
        st.open_save_path_modal("workspace", Some("doc-001".to_string()), "Invoice.pdf");
        assert!(st.dialog_locked);
        assert!(matches!(st.modal, ModalState::SavePath(_)));

        st.begin_download(42, "Invoice.pdf".to_string(), 0);
        assert!(st.dialog_locked);
        assert_eq!(st.downloads.len(), 1);
        assert_eq!(st.downloads[0].progress_percent(), None);

        st.close_modal();
        assert!(!st.dialog_locked);
        assert_eq!(st.modal, ModalState::None);
    }

    #[test]
    fn visible_documents_sort_and_locale_switch() {
        let mut st = AppState::seeded_mock(false);
        st.settings.sort_order = SortOrder::NameAsc;
        let names: Vec<String> = st.visible_documents().into_iter().map(|d| d.title).collect();
        assert_eq!(
            names,
            vec![
                "Contract_NDA_Signed.pdf",
                "Scan_20261230_Invoice_A1.pdf",
                "Screenshot_OCR_Notes.png"
            ]
        );

        st.set_locale(LocaleId::IdId);
        assert_eq!(st.strings().export_pdf, "Ekspor PDF");
        assert_eq!(st.strings().tab_home, "Beranda");
        assert_eq!(st.strings().action_to_word, "Ke Word");
        st.set_locale(LocaleId::ZhCn);
        assert_eq!(st.strings().ocr_screenshot, "截图识字");

        st.toggle_doc_selected("doc-001");
        assert!(st.selected_doc_ids.contains(&"doc-001".to_string()));
        st.toggle_doc_selected("doc-001");
        assert!(!st.selected_doc_ids.contains(&"doc-001".to_string()));
        st.navigate(AppRoute::Tools);
        assert_eq!(st.route, AppRoute::Tools);
    }
}
