mod adapters;
mod apply;
mod catalog;
mod codex_mcp;
mod commands;
mod discover;
mod error;
mod frontmatter;
mod import_asset;
mod logging;
mod mcp_fields;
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

/// 2 MiB per file, one rotated copy kept: a diagnostic trail without unbounded
/// disk use on machines the app does not control.
const LOG_FILE_LIMIT: u128 = 2 * 1024 * 1024;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(logging::level())
                .max_file_size(LOG_FILE_LIMIT)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: Some("agent-sync".to_string()),
                    }),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                ])
                .build(),
        )
        .setup(|app| {
            let started = std::time::Instant::now();
            log::info!(
                target: "agent_sync",
                "start {} v{} on {} ({} bit)",
                app.package_info().name,
                app.package_info().version,
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            let store = StateStore::load(app.handle())?;
            log::info!(
                target: "agent_sync",
                "state + library ready in {}ms",
                started.elapsed().as_millis()
            );
            app.manage(store);
            logging::spawn_main_thread_watchdog(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_platform,
            commands::list_wsl_distros,
            commands::get_log_dir,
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
            commands::read_merged_rule,
            commands::reorder_rules,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
