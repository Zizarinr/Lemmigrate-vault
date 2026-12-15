//! Library entry point for the `lemmigrate-gui` Tauri v2 desktop application.

pub mod commands;
pub mod state;
pub mod terminal;

use state::MigrationState;

/// Configures and launches the Tauri v2 desktop wizard window.
///
/// Terminates the process with exit code `1` if the Windows `WebView2` runtime
/// cannot initialize the application window.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(MigrationState::new())
        .invoke_handler(tauri::generate_handler![
            commands::get_environment_info,
            commands::estimate_machine,
            commands::measure_folder,
            commands::inspect_archive,
            commands::start_capture,
            commands::start_restore,
            commands::scan_lan_peers,
            commands::start_lan_send,
            commands::start_lan_receive,
            commands::cancel_operation,
            commands::relaunch_as_admin,
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        eprintln!("failed to start Lemmigrate GUI: {error}");
        std::process::exit(1);
    }
}
