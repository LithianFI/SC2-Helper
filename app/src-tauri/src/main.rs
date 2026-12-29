// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod army;
mod build_choice;
mod build_diff;
mod build_record;
mod builds;
mod close_guard;
mod commands;
mod cues;
mod detail;
mod draft;
mod export;
mod game_state;
mod game_time;
mod key_steps;
mod library;
mod live;
mod live_record;
mod locks;
mod minimap;
mod obs;
mod opening_timings;
mod opponents;
mod overlay;
mod planned;
mod reference;
mod setting_values;
mod settings;
mod speech;
mod stream;
mod turn;
mod win_chance;
mod win_model;
mod worker_targets;

use std::sync::Arc;
use tauri::{Emitter, Manager, WindowEvent};

/// The window from tauri.conf.json; closing it quits, even with the overlay window open.
const MAIN_WINDOW_LABEL: &str = "main";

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
                let store = library.store()?;
                Arc::new(cues::CueControl::load(&store)?)
            };
            let overlay = {
                let store = library.store()?;
                overlay::Overlay::start(app.handle(), &store)?
            };
            let stream = {
                let store = library.store()?;
                Arc::new(stream::StreamCard::start(&store)?)
            };
            let obs = {
                let store = library.store()?;
                obs::ObsLink::start(&store, library::database_path(&data_dir))?
            };
            let live = live::start(
                app.handle(),
                live::LiveSetup {
                    database: library::database_path(&data_dir),
                    owners: Arc::clone(&library.folders),
                    cues: Arc::clone(&cues),
                    builds_dir: builds_folder.0.clone(),
                    overlay: Arc::clone(&overlay),
                    obs: Arc::clone(&obs),
                    stream: Arc::clone(&stream),
                },
            );
            app.manage(library);
            app.manage(live);
            app.manage(builds_folder);
            app.manage(cues);
            app.manage(overlay);
            app.manage(stream);
            app.manage(obs);
            Ok(())
        })
        .manage(close_guard::UnsavedEdits::default())
        .on_window_event(|window, event| {
            if window.label() != MAIN_WINDOW_LABEL {
                return;
            }
            match event {
                WindowEvent::CloseRequested { api, .. } if has_unsaved_edits(window) => {
                    api.prevent_close();
                    if let Err(error) = window.emit(close_guard::CLOSE_REQUESTED_EVENT, ()) {
                        eprintln!("failed to ask about unsaved edits: {error}");
                    }
                }
                WindowEvent::Destroyed => window.app_handle().exit(0),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_games,
            commands::game_detail,
            minimap::map_image,
            commands::library_status,
            commands::live_state,
            builds::list_builds,
            build_choice::select_build,
            build_choice::live_build_options,
            build_choice::set_live_build_options,
            planned::compare_build,
            build_diff::compare_builds,
            close_guard::set_unsaved_edits,
            close_guard::close_main_window,
            planned::planned_build,
            planned::pick_game_build,
            builds::save_build,
            builds::create_build,
            builds::delete_build,
            builds::known_build_units,
            builds::spoken_step_texts,
            key_steps::key_build_steps,
            build_record::build_record,
            build_record::build_results,
            builds::general_reminders,
            builds::save_general_reminders,
            cues::cue_settings,
            cues::set_cue_settings,
            cues::set_cue_voice,
            cues::test_cue_voice,
            settings::game_filters,
            settings::set_game_filters,
            settings::live_align,
            settings::set_live_align,
            settings::tilt_streak,
            settings::set_tilt_streak,
            settings::focus_goal,
            settings::set_focus_goal,
            settings::list_sorts,
            settings::set_list_sort,
            worker_targets::worker_targets,
            worker_targets::set_worker_targets,
            overlay::overlay_settings,
            overlay::set_overlay_settings,
            overlay::preview_overlay,
            stream::stream_status,
            stream::set_stream_settings,
            stream::show_stream_card,
            stream::set_stream_session,
            obs::obs_status,
            obs::set_obs_settings,
            obs::obs_scene_names,
            obs::game_recording,
            obs::open_game_recording,
            export::save_export,
            accounts::list_accounts,
            accounts::set_account_included,
            accounts::add_starcraft_folder,
            accounts::remove_starcraft_folder,
            reference::add_reference_folder,
            reference::remove_reference_folder,
            reference::list_reference_games,
            reference::list_reference_rows,
            opening_timings::opening_timings_view,
            win_model::win_model_status,
            win_model::add_training_folder,
            win_model::remove_training_folder,
            win_model::reset_win_model,
            win_model::recalibrate_win_model,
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

fn has_unsaved_edits(window: &tauri::Window) -> bool {
    window
        .state::<close_guard::UnsavedEdits>()
        .0
        .load(std::sync::atomic::Ordering::Relaxed)
}
