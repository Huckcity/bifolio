//! Bifolio Native Desktop Application (Tauri v2).
//!
//! Wires the native OS menu bar, CLI / OS file-association startup handling,
//! dialog & opener plugins, and all in-process Rust localization commands.

#![forbid(unsafe_code)]

pub mod commands;

use std::path::Path;

use commands::DesktopState;
use tauri::Emitter;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use tauri::Manager;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

const SUPPORTED_ASSOC_EXTS: &[&str] = &[
    "xlf",
    "xliff",
    "sdlxliff",
    "mqxliff",
    "po",
    "pot",
    "ftl",
    "tmx",
    "tbx",
    "xml",
    "strings",
    "xcstrings",
    "json",
    "arb",
    "yaml",
    "yml",
    "properties",
];

fn extract_startup_file_from_args() -> Option<String> {
    for arg in std::env::args().skip(1) {
        if arg.starts_with('-') {
            continue;
        }
        let path = Path::new(&arg);
        if path.is_file() {
            return Some(arg);
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str())
            && SUPPORTED_ASSOC_EXTS.contains(&ext.to_ascii_lowercase().as_str())
        {
            return Some(arg);
        }
    }
    None
}

fn build_app_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<Menu<R>> {
    let open_item = MenuItem::with_id(app, "file.open", "Open File…", true, Some("CmdOrCtrl+O"))?;
    let save_item = MenuItem::with_id(app, "file.save", "Save File", true, Some("CmdOrCtrl+S"))?;
    let save_as_item = MenuItem::with_id(
        app,
        "file.save_as",
        "Save As…",
        true,
        Some("CmdOrCtrl+Shift+S"),
    )?;
    let export_pack_item = MenuItem::with_id(
        app,
        "file.export_review_pack",
        "Export Review Pack…",
        true,
        Some("CmdOrCtrl+E"),
    )?;
    let load_tmx_item = MenuItem::with_id(
        app,
        "file.load_tmx",
        "Load TMX into SQLite TM…",
        true,
        None::<&str>,
    )?;
    let load_tbx_item = MenuItem::with_id(
        app,
        "file.load_tbx",
        "Load TBX Termbase…",
        true,
        None::<&str>,
    )?;

    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &open_item,
            &save_item,
            &save_as_item,
            &PredefinedMenuItem::separator(app)?,
            &export_pack_item,
            &PredefinedMenuItem::separator(app)?,
            &load_tmx_item,
            &load_tbx_item,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some("Quit Bifolio"))?,
        ],
    )?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    let run_lqa_item = MenuItem::with_id(
        app,
        "tools.run_lqa",
        "Run 44-Rule LQA",
        true,
        Some("CmdOrCtrl+L"),
    )?;
    let leverage_item = MenuItem::with_id(
        app,
        "tools.leverage",
        "Analyze TM Leverage",
        true,
        None::<&str>,
    )?;
    let activate_licence_item = MenuItem::with_id(
        app,
        "tools.activate_licence",
        "Activate Offline Licence…",
        true,
        None::<&str>,
    )?;

    let tools_menu = Submenu::with_items(
        app,
        "Tools",
        true,
        &[
            &run_lqa_item,
            &leverage_item,
            &PredefinedMenuItem::separator(app)?,
            &activate_licence_item,
        ],
    )?;

    let docs_item = MenuItem::with_id(
        app,
        "help.docs",
        "Bifolio Documentation",
        true,
        None::<&str>,
    )?;
    let pricing_item = MenuItem::with_id(
        app,
        "help.pricing",
        "Pro Licensing (bifolio.io)",
        true,
        None::<&str>,
    )?;

    let help_menu = Submenu::with_items(app, "Help", true, &[&docs_item, &pricing_item])?;

    Menu::with_items(app, &[&file_menu, &edit_menu, &tools_menu, &help_menu])
}

/// Launch the native Bifolio desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let startup_file = extract_startup_file_from_args();
    let state = DesktopState::new(startup_file);

    let app = tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let menu = build_app_menu(app.handle())?;
            app.set_menu(menu)?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let _ = app.emit("menu-action", id);
        })
        .invoke_handler(tauri::generate_handler![
            commands::open_local_file,
            commands::save_local_file,
            commands::import_local_tmx,
            commands::query_local_tm,
            commands::concordance_local_tm,
            commands::analyze_leverage,
            commands::load_local_tbx,
            commands::run_native_lqa,
            commands::parse_icu_native,
            commands::eval_plural_native,
            commands::segment_srx_native,
            commands::pseudo_localize_native,
            commands::export_review_pack,
            commands::save_text_file,
            commands::get_licence_status,
            commands::activate_licence_key,
            commands::get_startup_file,
            commands::get_default_tm_db_path,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Bifolio desktop application");

    app.run(|app_handle, event| {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let tauri::RunEvent::Opened { urls } = event {
            if let Some(first) = urls.first() {
                if let Ok(path) = first.to_file_path() {
                    let path_str = path.display().to_string();
                    if let Some(state) = app_handle.try_state::<DesktopState>() {
                        state.set_startup_file(path_str.clone());
                    }
                    let _ = app_handle.emit("open-file-request", path_str);
                }
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let _ = (app_handle, event);
    });
}
