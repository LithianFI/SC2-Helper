// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod builds;
mod commands;
mod cues;
mod detail;
mod draft;
mod export;
mod library;
mod live;
mod live_record;
mod opponents;
mod reference;
mod settings;

use std::sync::Arc;
use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            // Windows can move Documents to another drive or into OneDrive under another name.
            let documents_dir = app.path().document_dir().ok();
            let library = library::start(app.handle(), &data_dir, documents_dir)?;
            let builds_folder = builds::prepare(&data_dir)?;
            let cues = {
                let store = library.store.lock().map_err(|error| error.to_string())?;
                Arc::new(cues::CueControl::load(&store)?)
            };
            let live = live::start(
                app.handle(),
                live::LiveSetup {
                    database: library::database_path(&data_dir),
                    owners: Arc::clone(&library.folders),
                    cues: Arc::clone(&cues),
                    builds_dir: builds_folder.0.clone(),
                },
            );
            app.manage(library);
            app.manage(live);
            app.manage(builds_folder);
            app.manage(cues);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_games,
            commands::game_detail,
            commands::library_status,
            commands::live_state,
            builds::list_builds,
            builds::select_build,
            builds::compare_build,
            builds::planned_build,
            builds::pick_game_build,
            builds::save_build,
            builds::create_build,
            builds::delete_build,
            builds::known_build_units,
            builds::general_reminders,
            builds::save_general_reminders,
            cues::cue_settings,
            cues::set_cue_settings,
            settings::game_filters,
            settings::set_game_filters,
            settings::live_align,
            settings::set_live_align,
            settings::tilt_streak,
            settings::set_tilt_streak,
            export::save_export,
            accounts::list_accounts,
            accounts::set_account_included,
            accounts::add_starcraft_folder,
            accounts::remove_starcraft_folder,
            reference::add_reference_folder,
            reference::remove_reference_folder,
            reference::list_reference_games,
            reference::list_reference_rows,
            draft::draft_build_from_game,
            draft::save_build_from_game,
            opponents::list_opponents,
            opponents::opponent_games,
            opponents::set_opponent_note,
            opponents::set_opponent_labels,
            opponents::opponent_labels_in_use
        ])
        .run(tauri::generate_context!())
        .expect("failed to start SC2 Helper");
}
