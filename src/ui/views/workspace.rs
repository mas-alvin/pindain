//! Workspace & Folders views backed by real SQLite persistence and file/PDF services.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::document::ROOT_FOLDER_ID;
use crate::models::SortOrder;
use crate::services::{AppServices, ImageProcessor, StorageRepository};
use crate::state::AppState;
use crate::ui::actions;
use crate::ui::icons::IconFolder;

/// Recent documents and folder browser view.
#[component]
pub fn WorkspaceView(mut state: Signal<AppState>, folders_only: bool) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let mut new_folder_name = use_signal(String::new);

    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let docs = snapshot.visible_documents();
    let active_folder = snapshot.active_folder_id.clone();

    let sort_value = match snapshot.settings.sort_order {
        SortOrder::CreateDesc => "0",
        SortOrder::CreateAsc => "1",
        SortOrder::NameDesc => "2",
        SortOrder::NameAsc => "3",
        SortOrder::UpdateDesc => "4",
        SortOrder::UpdateAsc => "5",
    };

    let svc_sort = services.clone();
    let svc_new_folder = services.clone();
    let svc_import = services.clone();
    let svc_capture = services.clone();
    let svc_sample = services.clone();

    rsx! {
        div { class: "workspace-wrap",
            div { class: "workspace-toolbar",
                input {
                    class: "search-input",
                    r#type: "search",
                    placeholder: "Search documents...",
                    value: "{snapshot.search_query}",
                    oninput: move |ev| state.write().search_query = ev.value(),
                }
                select {
                    class: "sort-select",
                    value: "{sort_value}",
                    onchange: move |ev| {
                        let order = match ev.value().as_str() {
                            "1" => SortOrder::CreateAsc,
                            "2" => SortOrder::NameDesc,
                            "3" => SortOrder::NameAsc,
                            "4" => SortOrder::UpdateDesc,
                            "5" => SortOrder::UpdateAsc,
                            _ => SortOrder::CreateDesc,
                        };
                        let mut st = state.write();
                        st.settings.sort_order = order;
                        let _ = svc_sort.storage.save_settings(&st.settings);
                        if let Ok(reloaded) = svc_sort.reload_documents(order) {
                            st.documents = reloaded;
                        }
                    },
                    option { value: "0", "Newest Created" }
                    option { value: "1", "Oldest Created" }
                    option { value: "2", "Name (Z-A)" }
                    option { value: "3", "Name (A-Z)" }
                    option { value: "4", "Recently Updated" }
                    option { value: "5", "Oldest Updated" }
                }
                button {
                    class: "btn-outline",
                    onclick: move |_| actions::import_local_image_via_picker(svc_import.clone(), state),
                    "{strings.ocr_local_image}"
                }
                button {
                    class: "btn-primary",
                    onclick: move |_| actions::start_capture_session(svc_capture.clone(), state),
                    "{strings.ocr_screenshot}"
                }
            }

            div { style: "display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:10px;",
                div { class: "folder-chips",
                    for fld in snapshot.folders.iter() {
                        {
                            let fid = fld.id.clone();
                            let fid_del = fid.clone();
                            let is_active = fid == active_folder;
                            let fname = fld.name.clone();
                            let can_delete = fid != ROOT_FOLDER_ID;
                            let svc_del_fld = services.clone();
                            rsx! {
                                div {
                                    key: "{fid}",
                                    style: "display:inline-flex; align-items:center; gap:2px;",
                                    button {
                                        class: if is_active { "folder-chip active" } else { "folder-chip" },
                                        onclick: move |_| state.write().active_folder_id = fid.clone(),
                                        IconFolder {}
                                        span { "{fname}" }
                                    }
                                    if folders_only && can_delete {
                                        button {
                                            class: "btn-neutral",
                                            style: "height:26px; padding:0 6px; font-size:11px; color:#FF5348;",
                                            title: "Delete Folder",
                                            onclick: move |_| {
                                                if svc_del_fld.storage.delete_folder(&fid_del).is_ok() {
                                                    let mut st = state.write();
                                                    if st.active_folder_id == fid_del {
                                                        st.active_folder_id = ROOT_FOLDER_ID.to_string();
                                                    }
                                                    if let Ok(flds) = svc_del_fld.storage.list_folders() {
                                                        st.folders = flds;
                                                    }
                                                    if let Ok(d) = svc_del_fld.reload_documents(st.settings.sort_order) {
                                                        st.documents = d;
                                                    }
                                                }
                                            },
                                            "×"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { style: "display:flex; align-items:center; gap:6px;",
                    input {
                        class: "search-input",
                        style: "min-width:140px; height:30px; font-size:13px;",
                        r#type: "text",
                        placeholder: "New folder name...",
                        value: "{new_folder_name}",
                        oninput: move |ev| new_folder_name.set(ev.value()),
                    }
                    button {
                        class: "btn-neutral",
                        style: "height:30px;",
                        onclick: move |_| {
                            let name = new_folder_name.read().trim().to_string();
                            if name.is_empty() {
                                return;
                            }
                            if let Ok(flds) = svc_new_folder.create_folder(&name) {
                                state.write().folders = flds;
                                new_folder_name.set(String::new());
                            }
                        },
                        "+ Folder"
                    }
                }
            }

            if !folders_only {
                if docs.is_empty() {
                    div {
                        style: "padding:36px 24px; border:1px dashed #CCCCCC; border-radius:4px; text-align:center; background:#F5F6F7; display:flex; flex-direction:column; align-items:center; gap:12px;",
                        p { style: "font-size:16px; font-weight:500; color:#212121;",
                            "No scanned documents yet in this folder."
                        }
                        p { style: "font-size:13px; color:#5A5A5A;",
                            "Import an image, capture a region, or generate a sample scan to test crop, filters, OCR, and PDF export."
                        }
                        div { style: "display:flex; flex-wrap:wrap; gap:8px; justify-content:center; margin-top:4px;",
                            button {
                                class: "btn-primary",
                                onclick: move |_| actions::create_sample_scan_document(svc_sample.clone(), state),
                                "Create Sample Scan"
                            }
                        }
                    }
                } else {
                    div { class: "doc-grid",
                        for doc in docs {
                            {
                                let doc_id = doc.id.clone();
                                let doc_title = doc.title.clone();
                                let export_name = if doc_title.ends_with(".pdf") {
                                    doc_title.clone()
                                } else {
                                    format!("{doc_title}.pdf")
                                };
                                let doc_id_open = doc_id.clone();
                                let doc_id_export = doc_id.clone();
                                let doc_id_del = doc_id.clone();
                                let thumb_data_url = doc
                                    .thumbnail_path
                                    .as_deref()
                                    .and_then(|p| std::fs::read(p).ok())
                                    .map(|b| services.processor.to_png_data_url(&b));
                                let svc_open = services.clone();
                                let svc_del = services.clone();

                                rsx! {
                                    article { key: "{doc_id}", class: "doc-card",
                                        div { class: "doc-thumb",
                                            if let Some(ref url) = thumb_data_url {
                                                img {
                                                    src: "{url}",
                                                    style: "max-width:100%; max-height:100%; object-fit:contain; border-radius:2px; box-shadow:0 2px 6px rgba(0,0,0,0.08);"
                                                }
                                            } else {
                                                div { class: "doc-thumb-sheet",
                                                    div { class: "doc-thumb-line", style: "width:70%; background:#19BCAA;" }
                                                    div { class: "doc-thumb-line", style: "width:92%;" }
                                                    div { class: "doc-thumb-line", style: "width:84%;" }
                                                    div { class: "doc-thumb-line", style: "width:60%;" }
                                                }
                                            }
                                        }
                                        div { class: "doc-meta",
                                            div { class: "doc-title", "{doc_title}" }
                                            div { class: "doc-sub",
                                                span { "{doc.page_count} pages" }
                                                span { "{doc.updated_at.format(\"%Y-%m-%d\")}" }
                                            }
                                            div { class: "doc-tags",
                                                for tag in doc.tags.iter() {
                                                    span { key: "{tag}", class: "doc-tag", "{tag}" }
                                                }
                                            }
                                            div { class: "doc-actions",
                                                button {
                                                    class: "btn-outline",
                                                    style: "flex:1; height:30px; font-size:12px;",
                                                    onclick: move |_| {
                                                        actions::open_document_in_studio(
                                                            svc_open.clone(),
                                                            state,
                                                            doc_id_open.clone(),
                                                        );
                                                    },
                                                    "{strings.ocr_result_title}"
                                                }
                                                button {
                                                    class: "btn-primary",
                                                    style: "flex:1; height:30px; font-size:12px;",
                                                    onclick: move |_| {
                                                        state.write().open_save_path_modal(
                                                            "workspace",
                                                            Some(doc_id_export.clone()),
                                                            &export_name,
                                                        );
                                                    },
                                                    "{strings.export_pdf}"
                                                }
                                                button {
                                                    class: "btn-neutral",
                                                    style: "height:30px; padding:0 8px; font-size:12px; color:#FF5348;",
                                                    title: "Delete Document",
                                                    onclick: move |_| {
                                                        if svc_del.storage.delete_document(&doc_id_del).is_ok() {
                                                            let mut st = state.write();
                                                            if let Ok(reloaded) = svc_del.reload_documents(st.settings.sort_order) {
                                                                st.documents = reloaded;
                                                            }
                                                        }
                                                    },
                                                    "×"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
