//! Workspace & Folders views supporting Compact (`520px`), Expanded (`1280px`), and Mobile.

use dioxus::prelude::*;

use crate::models::{ClipType, FilterPreset, SortOrder};
use crate::state::{AppRoute, AppState};
use crate::ui::icons::IconFolder;

/// Recent documents and folder browser view.
#[component]
pub fn WorkspaceView(mut state: Signal<AppState>, folders_only: bool) -> Element {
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
                        state.write().settings.sort_order = order;
                    },
                    option { value: "0", "Newest Created" }
                    option { value: "1", "Oldest Created" }
                    option { value: "2", "Name (Z-A)" }
                    option { value: "3", "Name (A-Z)" }
                    option { value: "4", "Recently Updated" }
                    option { value: "5", "Oldest Updated" }
                }
                button {
                    class: "btn-primary",
                    onclick: move |_| state.write().navigate(AppRoute::HomeLauncher),
                    "+ {strings.nav_quick_ocr}"
                }
            }

            div { class: "folder-chips",
                for fld in snapshot.folders.iter() {
                    {
                        let fid = fld.id.clone();
                        let is_active = fid == active_folder;
                        let fname = fld.name.clone();
                        rsx! {
                            button {
                                key: "{fid}",
                                class: if is_active { "folder-chip active" } else { "folder-chip" },
                                onclick: move |_| state.write().active_folder_id = fid.clone(),
                                IconFolder {}
                                span { "{fname}" }
                            }
                        }
                    }
                }
            }

            if !folders_only {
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
                            rsx! {
                                article { key: "{doc_id}", class: "doc-card",
                                    div { class: "doc-thumb",
                                        div { class: "doc-thumb-sheet",
                                            div { class: "doc-thumb-line", style: "width:70%; background:#19BCAA;" }
                                            div { class: "doc-thumb-line", style: "width:92%;" }
                                            div { class: "doc-thumb-line", style: "width:84%;" }
                                            div { class: "doc-thumb-line", style: "width:60%;" }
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
                                                    let mut st = state.write();
                                                    st.selected_document_id = Some(doc_id_open.clone());
                                                    st.ocr_session.document_id = Some(doc_id_open.clone());
                                                    st.ocr_session.clip_type = ClipType::LocalFile;
                                                    st.ocr_session.filter = FilterPreset::AutoEnhance;
                                                    st.ocr_session.editable_text = format!(
                                                        "Document: {}\n\nClean-room OCR preview ready for editing & export.",
                                                        doc_title
                                                    );
                                                    st.navigate(AppRoute::ResultStudio);
                                                },
                                                "{strings.ocr_result_title}"
                                            }
                                            button {
                                                class: "btn-primary",
                                                style: "flex:1; height:30px; font-size:12px;",
                                                onclick: move |_| {
                                                    state.write().open_save_path_modal("workspace", &export_name);
                                                },
                                                "{strings.export_pdf}"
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
