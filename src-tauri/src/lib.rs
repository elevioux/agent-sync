mod adapters;
mod apply;
mod catalog;
mod codex_mcp;
mod commands;
mod discover;
mod error;
mod frontmatter;
mod import_asset;
mod models;
mod path_util;
mod runtime;
mod scan;
mod state_store;

#[cfg(test)]
mod flows_test;
#[cfg(test)]
mod format_contract;

use state_store::StateStore;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let store = StateStore::load(app.handle())?;
            app.manage(store);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_platform,
            commands::list_wsl_distros,
            commands::get_state,
            commands::scan_assets,
            commands::import_skill,
            commands::import_mcp,
            commands::save_mcp,
            commands::get_mcp,
            commands::get_skill_md,
            commands::update_skill_md,
            commands::save_rule,
            commands::update_rule,
            commands::add_project,
            commands::add_agents,
            commands::remove_agent,
            commands::remove_project,
            commands::list_external_assets,
            commands::toggle_asset,
            commands::set_library_asset_enabled,
            commands::delete_library_asset,
            commands::asset_destination,
            commands::read_merged_rule,
            commands::reorder_rules,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
