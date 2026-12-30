//! Unified Workspace & Folders views delivering Desktop/Web parity (Linux & Windows)
//! and Mobile UI parity matching the quick-grid + recent document cards pattern.

use std::sync::Arc;

use chrono::Local;
use dioxus::prelude::*;

use crate::models::document::ROOT_FOLDER_ID;
use crate::models::{Document, ExportFormat, SortOrder};
use crate::services::{AppServices, ImageProcessor, StorageRepository};
use crate::state::{AppRoute, AppState, ModalState, ViewportMode, WorkspaceViewMode};
use crate::ui::actions;
use crate::ui::icons::{
    IconCrownGold, IconDocPageCount, IconFolder, IconGridView, IconInfinityBadge, IconListView,
    IconSearch, IconSparkle,
};
use crate::ui::views::tools::QuickToolsSection;

fn load_thumb_url(services: &AppServices, doc: &Document) -> Option<String> {
    doc.thumbnail_path
        .as_deref()
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| services.processor.to_png_data_url(&b))
}

fn format_doc_timestamp(doc: &Document) -> String {
    doc.updated_at
        .with_timezone(&Local)
        .format("%d/%m/%Y %H:%M")
        .to_string()
}

fn export_pdf_name(doc: &Document) -> String {
    if doc.title.to_ascii_lowercase().ends_with(".pdf") {
        doc.title.clone()
    } else {
        format!("{}.pdf", doc.title)
    }
}

fn apply_sort_change(services: &AppServices, mut state: Signal<AppState>, value: &str) {
    let order = match value {
        "1" => SortOrder::CreateAsc,
        "2" => SortOrder::NameDesc,
        "3" => SortOrder::NameAsc,
        "4" => SortOrder::UpdateDesc,
        "5" => SortOrder::UpdateAsc,
        _ => SortOrder::CreateDesc,
    };
    let mut st = state.write();
    st.settings.sort_order = order;
    let _ = services.storage.save_settings(&st.settings);
    if let Ok(reloaded) = services.reload_documents(order) {
        st.documents = reloaded;
    }
}

/// Recent documents (`Beranda`/`Terbaru`) and Folder browser (`File Saya`/`File`).
#[component]
pub fn WorkspaceView(mut state: Signal<AppState>, folders_only: bool) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let mut new_folder_name = use_signal(String::new);

    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let docs = snapshot.visible_documents();
    let active_folder = snapshot.active_folder_id.clone();
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios")) || snapshot.viewport == ViewportMode::Mobile;
    let view_mode = snapshot.workspace_view_mode;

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
    let svc_sample = services.clone();

    if is_mobile {
        return rsx! {
            div { class: "mobile-scroll-wrap",
                div { class: "mobile-top-header",
                    div { class: "mobile-search-pill",
                        IconSearch {}
                        input {
                            class: "mobile-search-input",
                            r#type: "search",
                            placeholder: "{strings.search_placeholder}",
                            value: "{snapshot.search_query}",
                            oninput: move |ev| state.write().search_query = ev.value(),
                        }
                    }
                    button {
                        class: "free-badge-pill",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: false };
                        },
                        IconInfinityBadge {}
                        span { "Free" }
                    }
                    button {
                        class: "crown-icon-btn",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: true };
                        },
                        IconCrownGold {}
                    }
                }

                if !folders_only {
                    QuickToolsSection { state, is_mobile: true }
                    div { class: "mobile-section-divider" }
                    div { class: "section-header-row",
                        h2 { class: "section-heading", "{strings.recent_heading}" }
                        button {
                            class: "section-link-btn",
                            onclick: move |_| state.write().navigate(AppRoute::Folders),
                            span { "{strings.view_all} ›" }
                        }
                    }
                } else {
                    div { style: "padding:10px 16px; display:flex; flex-direction:column; gap:10px;",
                        div { style: "display:flex; align-items:center; justify-content:space-between; gap:8px;",
                            h2 { class: "section-heading", "{strings.my_files}" }
                            select {
                                class: "sort-select",
                                style: "height:30px; font-size:12px;",
                                value: "{sort_value}",
                                onchange: move |ev| apply_sort_change(&svc_sort, state, &ev.value()),
                                option { value: "0", "Terbaru" }
                                option { value: "1", "Terlama" }
                                option { value: "3", "Nama A-Z" }
                                option { value: "2", "Nama Z-A" }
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

                        div { style: "display:flex; align-items:center; gap:6px;",
                            input {
                                class: "search-input",
                                style: "height:32px; font-size:12px;",
                                r#type: "text",
                                placeholder: "Folder baru...",
                                value: "{new_folder_name}",
                                oninput: move |ev| new_folder_name.set(ev.value()),
                            }
                            button {
                                class: "btn-neutral",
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
                    div { class: "mobile-section-divider" }
                }

                if docs.is_empty() {
                    div { style: "margin:16px; padding:28px 18px; border:1px dashed #D0D5DD; border-radius:12px; text-align:center; background:#F7F8FA; display:flex; flex-direction:column; align-items:center; gap:10px;",
                        p { style: "font-size:14px; font-weight:600; color:#1F2329;", "Belum ada dokumen di folder ini." }
                        p { style: "font-size:12px; color:#646A73;", "Ketuk tombol kamera di pojok kanan bawah atau buat contoh scan." }
                        button {
                            class: "btn-primary",
                            onclick: move |_| actions::create_sample_scan_document(svc_sample.clone(), state),
                            "Sample Scan"
                        }
                    }
                } else {
                    div { class: "mobile-doc-list",
                        for doc in docs {
                            {
                                let doc_id = doc.id.clone();
                                let doc_title = doc.title.clone();
                                let ts = format_doc_timestamp(&doc);
                                let export_name = export_pdf_name(&doc);
                                let is_checked = snapshot.selected_doc_ids.contains(&doc_id);
                                let thumb_url = load_thumb_url(&services, &doc);

                                let id_chk = doc_id.clone();
                                let id_share = doc_id.clone();
                                let id_word = doc_id.clone();
                                let id_view = doc_id.clone();
                                let id_btn_view = doc_id.clone();
                                let svc_word = services.clone();
                                let svc_view = services.clone();
                                let svc_btn_view = services.clone();

                                rsx! {
                                    article { key: "{doc_id}", class: "mobile-doc-card",
                                        div { class: "mobile-doc-top",
                                            div {
                                                class: "mobile-doc-thumb",
                                                onclick: move |_| actions::open_document_in_studio(svc_view.clone(), state, id_view.clone()),
                                                if let Some(ref url) = thumb_url {
                                                    img {
                                                        src: "{url}",
                                                        style: "width:100%; height:100%; object-fit:cover;"
                                                    }
                                                } else {
                                                    div { class: "doc-thumb-sheet", style: "width:38px; height:50px; padding:6px 4px;",
                                                        div { class: "doc-thumb-line", style: "width:70%; background:#00B589;" }
                                                        div { class: "doc-thumb-line", style: "width:92%;" }
                                                        div { class: "doc-thumb-line", style: "width:76%;" }
                                                    }
                                                }
                                            }
                                            div { class: "mobile-doc-info",
                                                div { class: "mobile-doc-title", "{doc_title}" }
                                                div { class: "mobile-doc-meta",
                                                    span { "{ts}" }
                                                    span { "|" }
                                                    IconDocPageCount {}
                                                    span { "{doc.page_count}" }
                                                }
                                            }
                                            button {
                                                class: if is_checked { "doc-checkbox-btn checked" } else { "doc-checkbox-btn" },
                                                onclick: move |_| state.write().toggle_doc_selected(&id_chk),
                                                if is_checked { "✓" } else { "" }
                                            }
                                        }
                                        div { class: "mobile-doc-actions-row",
                                            button {
                                                class: "mobile-action-pill",
                                                onclick: move |_| {
                                                    state.write().open_save_path_modal_with_format(
                                                        "mobile",
                                                        Some(id_share.clone()),
                                                        &export_name,
                                                        ExportFormat::PdfMatchPhoto,
                                                    );
                                                },
                                                "{strings.action_share}"
                                            }
                                            button {
                                                class: "mobile-action-pill",
                                                onclick: move |_| actions::open_document_in_studio(svc_word.clone(), state, id_word.clone()),
                                                IconSparkle {}
                                                span { "{strings.action_to_word}" }
                                            }
                                            button {
                                                class: "mobile-action-pill",
                                                onclick: move |_| {
                                                    actions::open_document_in_studio(
                                                        svc_btn_view.clone(),
                                                        state,
                                                        id_btn_view.clone(),
                                                    );
                                                },
                                                "{strings.action_view}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };
    }

    // Unified Desktop & Web Workspace (identical across Linux and Windows)
    rsx! {
        div { class: "workspace-wrap",
            if !folders_only {
                div { class: "quick-tools-panel",
                    div { style: "display:flex; align-items:center; justify-content:space-between;",
                        span { style: "font-size:14px; font-weight:700; color:#1F2329;", "{strings.quick_tools}" }
                        button {
                            class: "section-link-btn",
                            onclick: move |_| state.write().navigate(AppRoute::Tools),
                            "{strings.all_tools} ›"
                        }
                    }
                    QuickToolsSection { state, is_mobile: false }
                }
            }

            div { class: "workspace-toolbar",
                div { style: "display:flex; align-items:center; gap:12px;",
                    h2 { style: "font-size:18px; font-weight:700; color:#1F2329;",
                        if folders_only { "{strings.my_files}" } else { "{strings.recent_heading}" }
                    }
                    if !folders_only {
                        button {
                            class: "section-link-btn",
                            onclick: move |_| state.write().navigate(AppRoute::Folders),
                            "{strings.view_all} ›"
                        }
                    }
                }

                div { style: "display:flex; flex-wrap:wrap; align-items:center; gap:8px;",
                    div { class: "view-mode-switch",
                        button {
                            class: if view_mode == WorkspaceViewMode::List { "view-mode-btn active" } else { "view-mode-btn" },
                            title: "List View",
                            onclick: move |_| state.write().workspace_view_mode = WorkspaceViewMode::List,
                            IconListView { active: view_mode == WorkspaceViewMode::List }
                        }
                        button {
                            class: if view_mode == WorkspaceViewMode::Grid { "view-mode-btn active" } else { "view-mode-btn" },
                            title: "Grid View",
                            onclick: move |_| state.write().workspace_view_mode = WorkspaceViewMode::Grid,
                            IconGridView { active: view_mode == WorkspaceViewMode::Grid }
                        }
                    }

                    select {
                        class: "sort-select",
                        value: "{sort_value}",
                        onchange: move |ev| apply_sort_change(&svc_sort, state, &ev.value()),
                        option { value: "0", "Newest Created" }
                        option { value: "1", "Oldest Created" }
                        option { value: "2", "Name (Z-A)" }
                        option { value: "3", "Name (A-Z)" }
                        option { value: "4", "Recently Updated" }
                        option { value: "5", "Oldest Updated" }
                    }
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
                                    style: "display:inline-flex; align-items:center; gap:4px;",
                                    button {
                                        class: if is_active { "folder-chip active" } else { "folder-chip" },
                                        onclick: move |_| state.write().active_folder_id = fid.clone(),
                                        IconFolder {}
                                        span { "{fname}" }
                                    }
                                    if folders_only && can_delete {
                                        button {
                                            class: "btn-neutral",
                                            style: "height:26px; min-height:26px; padding:0 7px; font-size:11px; color:#FF5348;",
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
                        style: "min-width:150px; height:32px; font-size:13px;",
                        r#type: "text",
                        placeholder: "New folder name...",
                        value: "{new_folder_name}",
                        oninput: move |ev| new_folder_name.set(ev.value()),
                    }
                    button {
                        class: "btn-neutral",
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

            if docs.is_empty() {
                div {
                    style: "padding:40px 24px; border:1px dashed #D0D5DD; border-radius:12px; text-align:center; background:#FFFFFF; display:flex; flex-direction:column; align-items:center; gap:12px;",
                    p { style: "font-size:16px; font-weight:600; color:#1F2329;",
                        "No scanned documents yet in this folder."
                    }
                    p { style: "font-size:13px; color:#646A73;",
                        "Import an image, capture a region, or create a sample scan to test crop, enhancement, OCR, and PDF export."
                    }
                    button {
                        class: "btn-primary",
                        onclick: move |_| actions::create_sample_scan_document(svc_sample.clone(), state),
                        "Create Sample Scan"
                    }
                }
            } else if view_mode == WorkspaceViewMode::List {
                div { class: "desktop-doc-list",
                    for doc in docs {
                        {
                            let doc_id = doc.id.clone();
                            let doc_title = doc.title.clone();
                            let ts = format_doc_timestamp(&doc);
                            let export_name = export_pdf_name(&doc);
                            let is_checked = snapshot.selected_doc_ids.contains(&doc_id);
                            let thumb_url = load_thumb_url(&services, &doc);

                            let id_chk = doc_id.clone();
                            let id_share = doc_id.clone();
                            let id_word = doc_id.clone();
                            let id_view = doc_id.clone();
                            let id_btn_view = doc_id.clone();
                            let id_del = doc_id.clone();
                            let svc_word = services.clone();
                            let svc_view = services.clone();
                            let svc_btn_view = services.clone();
                            let svc_del = services.clone();

                            rsx! {
                                div { key: "{doc_id}", class: "desktop-doc-row",
                                    div { class: "desktop-doc-row-main",
                                        button {
                                            class: if is_checked { "doc-checkbox-btn checked" } else { "doc-checkbox-btn" },
                                            onclick: move |_| state.write().toggle_doc_selected(&id_chk),
                                            if is_checked { "✓" } else { "" }
                                        }
                                        div {
                                            class: "mobile-doc-thumb",
                                            style: "cursor:pointer;",
                                            onclick: move |_| actions::open_document_in_studio(svc_view.clone(), state, id_view.clone()),
                                            if let Some(ref url) = thumb_url {
                                                img { src: "{url}", style: "width:100%; height:100%; object-fit:cover;" }
                                            } else {
                                                div { class: "doc-thumb-sheet", style: "width:38px; height:50px; padding:6px 4px;",
                                                    div { class: "doc-thumb-line", style: "width:70%; background:#00B589;" }
                                                    div { class: "doc-thumb-line", style: "width:90%;" }
                                                }
                                            }
                                        }
                                        div { class: "mobile-doc-info",
                                            div { class: "mobile-doc-title", "{doc_title}" }
                                            div { class: "mobile-doc-meta",
                                                span { "{ts}" }
                                                span { "·" }
                                                IconDocPageCount {}
                                                span { "{doc.page_count}" }
                                                for tag in doc.tags.iter() {
                                                    span { key: "{tag}", class: "doc-tag", "{tag}" }
                                                }
                                            }
                                        }
                                    }
                                    div { class: "desktop-doc-row-actions",
                                        button {
                                            class: "desktop-row-pill",
                                            onclick: move |_| {
                                                state.write().open_save_path_modal_with_format(
                                                    "workspace",
                                                    Some(id_share.clone()),
                                                    &export_name,
                                                    ExportFormat::PdfMatchPhoto,
                                                );
                                            },
                                            "{strings.action_share}"
                                        }
                                        button {
                                            class: "desktop-row-pill",
                                            onclick: move |_| actions::open_document_in_studio(svc_word.clone(), state, id_word.clone()),
                                            IconSparkle {}
                                            span { "{strings.action_to_word}" }
                                        }
                                        button {
                                            class: "desktop-row-pill primary",
                                            onclick: move |_| {
                                                actions::open_document_in_studio(
                                                    svc_btn_view.clone(),
                                                    state,
                                                    id_btn_view.clone(),
                                                );
                                            },
                                            "{strings.action_view}"
                                        }
                                        button {
                                            class: "btn-neutral",
                                            style: "height:30px; min-height:30px; padding:0 9px; color:#FF5348;",
                                            title: "Delete Document",
                                            onclick: move |_| {
                                                if svc_del.storage.delete_document(&id_del).is_ok() {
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
            } else {
                div { class: "doc-grid",
                    for doc in docs {
                        {
                            let doc_id = doc.id.clone();
                            let doc_title = doc.title.clone();
                            let ts = format_doc_timestamp(&doc);
                            let export_name = export_pdf_name(&doc);
                            let thumb_url = load_thumb_url(&services, &doc);

                            let id_share = doc_id.clone();
                            let id_word = doc_id.clone();
                            let id_del = doc_id.clone();
                            let svc_word = services.clone();
                            let svc_view = services.clone();
                            let svc_del = services.clone();

                            rsx! {
                                article { key: "{doc_id}", class: "doc-card",
                                    div {
                                        class: "doc-thumb",
                                        style: "cursor:pointer;",
                                        onclick: move |_| actions::open_document_in_studio(svc_view.clone(), state, doc_id.clone()),
                                        if let Some(ref url) = thumb_url {
                                            img {
                                                src: "{url}",
                                                style: "max-width:100%; max-height:100%; object-fit:contain; border-radius:4px;"
                                            }
                                        } else {
                                            div { class: "doc-thumb-sheet",
                                                div { class: "doc-thumb-line", style: "width:70%; background:#00B589;" }
                                                div { class: "doc-thumb-line", style: "width:92%;" }
                                                div { class: "doc-thumb-line", style: "width:84%;" }
                                                div { class: "doc-thumb-line", style: "width:60%;" }
                                            }
                                        }
                                    }
                                    div { class: "doc-meta",
                                        div { class: "doc-title", "{doc_title}" }
                                        div { class: "doc-sub",
                                            span { "{ts}" }
                                            span { "{doc.page_count} hal" }
                                        }
                                        div { class: "doc-actions",
                                            button {
                                                class: "desktop-row-pill",
                                                style: "flex:1;",
                                                onclick: move |_| {
                                                    state.write().open_save_path_modal_with_format(
                                                        "workspace",
                                                        Some(id_share.clone()),
                                                        &export_name,
                                                        ExportFormat::PdfMatchPhoto,
                                                    );
                                                },
                                                "{strings.action_share}"
                                            }
                                            button {
                                                class: "desktop-row-pill primary",
                                                style: "flex:1;",
                                                onclick: move |_| actions::open_document_in_studio(svc_word.clone(), state, id_word.clone()),
                                                "{strings.action_view}"
                                            }
                                            button {
                                                class: "btn-neutral",
                                                style: "height:32px; min-height:32px; padding:0 8px; color:#FF5348;",
                                                onclick: move |_| {
                                                    if svc_del.storage.delete_document(&id_del).is_ok() {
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
