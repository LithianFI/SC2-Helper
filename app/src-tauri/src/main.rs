// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod detail;
mod library;
mod live;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let library = library::start(app.handle(), &data_dir)?;
            let owners = library.folders.iter().map(|folder| folder.toon).collect();
            let live = live::start(app.handle(), library::database_path(&data_dir), owners);
            app.manage(library);
            app.manage(live);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_games,
            commands::game_detail,
            commands::library_status,
            commands::live_state
        ])
        .run(tauri::generate_context!())
        .expect("failed to start SC2 Helper");
}
