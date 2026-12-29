#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod error;
mod frame;
mod game;
mod jobs;
mod state;

use state::App;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            commands::package::game,
            commands::package::set_game_folder,
            commands::package::open_package,
            commands::package::close_package,
            commands::package::list_dir,
            commands::package::reveal,
            commands::package::search,
            commands::package::file_info,
            commands::package::find_file,
            commands::package::in_game,
            commands::package::open_folder,
            commands::content::read_file,
            commands::content::strings,
            commands::content::decode_file,
            commands::content::decode_text,
            commands::content::texture,
            commands::content::model_scene,
            commands::content::model_geometry,
            commands::extract::extract,
            commands::diff::diff,
            commands::mods::mods,
            commands::mods::plan_mod,
            commands::mods::build_mod,
            commands::mods::fix_mod,
            commands::mods::delete_mod,
            commands::languages::languages,
            commands::languages::install_languages,
            jobs::cancel,
        ])
        .run(tauri::generate_context!())
        .expect("cannot start the window");
}
