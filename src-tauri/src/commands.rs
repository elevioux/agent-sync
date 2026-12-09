use crate::adapters::agent_home;
use crate::apply::{self, project_name_from_path};
use crate::catalog;
use crate::discover::{self, ExternalAsset};
use crate::error::{AppError, AppResult};
use crate::import_asset;
use crate::models::{
    status_code, AgentKind, AgentTarget, AppState, ApplyStatus, AssetInfo, AssetKind, AssetToggle,
    McpManifest, PlatformInfo, ProjectAgentBinding, ProjectTarget, RuleFileView, Runtime,
};
use crate::runtime;
use crate::scan;
use crate::state_store::StateStore;
use std::path::{Path, PathBuf};
use tauri::State;
use uuid::Uuid;

/// Cheap on purpose: it must never touch WSL. Probing `wsl.exe` here (as this
/// command used to) put a cold WSL start on the main thread and froze the UI.
#[tauri::command(rename_all = "snake_case", async)]
pub fn get_platform() -> PlatformInfo {
    PlatformInfo {
        os: std::env::consts::OS.to_string(),
        is_windows: cfg!(windows),
    }
}

/// Async: enumerating distros spawns `wsl.exe`, which has been measured at
/// 6s cold. Off the main thread the window stays clickable while it runs.
#[tauri::command(rename_all = "snake_case", async)]
pub fn list_wsl_distros() -> AppResult<Vec<String>> {
    runtime::list_wsl_distros()
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_log_dir(app: tauri::AppHandle) -> Option<String> {
    crate::logging::dir(&app)
}

/// Timed log line for a command: fast calls stay at debug so the INFO trail only
/// carries what a user would notice.
fn log_took(command: &str, started: std::time::Instant, extra: &str) {
    let ms = started.elapsed().as_millis();
    if ms >= 500 {
        log::warn!(target: "agent_sync::ipc", "{command} took {ms}ms{extra}");
    } else {
        log::debug!(target: "agent_sync::ipc", "{command} took {ms}ms{extra}");
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_state(store: State<'_, StateStore>) -> AppResult<AppState> {
    let started = std::time::Instant::now();
    let state = store.get()?;
    log_took("get_state", started, "");
    Ok(state)
}

/// Add only the agents the user picked. Does not fill in the rest.
fn insert_agents(state: &mut AppState, selections: &[(AgentKind, Runtime)]) {
    for (kind, runtime) in selections {
        if state
            .agents
            .iter()
            .any(|agent| agent.kind == *kind && agent.runtime == *runtime)
        {
            continue;
        }
        state.agents.push(AgentTarget {
            id: Uuid::new_v4().to_string(),
            kind: kind.clone(),
            runtime: runtime.clone(),
            toggles: Default::default(),
        });
    }
}

#[cfg(test)]
mod ensure_agents_tests {
    use super::insert_agents;
    use crate::models::{AgentKind, AppState, ProjectTarget, Runtime};

    #[test]
    fn insert_agents_adds_only_the_selected_pair() {
        let mut state = AppState {
            projects: vec![ProjectTarget {
                id: "p1".into(),
                runtime: Runtime::Native,
                path: "/tmp/p".into(),
                name: "p".into(),
                agents: Vec::new(),
            }],
            ..Default::default()
        };
        insert_agents(&mut state, &[(AgentKind::Pi, Runtime::Native)]);
        assert_eq!(state.agents.len(), 1);
        assert_eq!(state.agents[0].kind, AgentKind::Pi);
        assert!(state.projects[0].agents.is_empty());

        insert_agents(&mut state, &[(AgentKind::Pi, Runtime::Native)]);
        assert_eq!(state.agents.len(), 1);
        assert!(state.projects[0].agents.is_empty());

        insert_agents(
            &mut state,
            &[(
                AgentKind::Pi,
                Runtime::Wsl {
                    distro: "Ubuntu".into(),
                },
            )],
        );
        assert_eq!(state.agents.len(), 2);
        assert!(state.projects[0].agents.is_empty());
        assert!(state.agents.iter().all(|agent| agent.kind == AgentKind::Pi));
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn scan_assets(store: State<'_, StateStore>) -> AppResult<Vec<AssetInfo>> {
    let started = std::time::Instant::now();
    let repo = store.repo_path()?;
    let assets = scan::scan_repo(&repo)?;
    log_took("scan_assets", started, &format!(" ({} assets)", assets.len()));
    Ok(assets)
}

#[tauri::command(rename_all = "snake_case")]
pub fn import_skill(
    store: State<'_, StateStore>,
    source_path: String,
    replace: bool,
) -> AppResult<Vec<AssetInfo>> {
    let source = PathBuf::from(source_path.trim());
    import_asset::import_skill(&source, replace)?;
    let repo = store.repo_path()?;
    scan::scan_repo(&repo)
}

#[tauri::command(rename_all = "snake_case")]
pub fn import_mcp(
    store: State<'_, StateStore>,
    source_path: String,
    replace: bool,
) -> AppResult<Vec<AssetInfo>> {
    let source = PathBuf::from(source_path.trim());
    let imported = import_asset::import_mcp(&source, replace)?;
    let repo = store.repo_path()?;
    let assets = scan::scan_repo(&repo)?;
    // Sources that mark an entry as disabled land in the library switched off.
    let disabled: Vec<String> = imported
        .iter()
        .filter(|entry| entry.disabled)
        .map(|entry| entry.name.clone())
        .collect();
    if !disabled.is_empty() {
        store.update(|state| {
            for asset in assets
                .iter()
                .filter(|asset| asset.kind == AssetKind::Mcp && disabled.contains(&asset.name))
            {
                state.library_enabled.insert(asset.id.clone(), false);
            }
            Ok(())
        })?;
    }
    Ok(assets)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_mcp(
    store: State<'_, StateStore>,
    manifest: McpManifest,
    replace: bool,
    asset_id: Option<String>,
) -> AppResult<LibraryMutation> {
    let repo_path = store.repo_path()?;
    if let Some(asset_id) = asset_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        let prepared = import_asset::prepare_mcp_manifest(&manifest)?;
        let current = catalog::load(&repo_path)?;
        let entry = current
            .assets
            .iter()
            .find(|asset| asset.id == asset_id && asset.kind == AssetKind::Mcp)
            .ok_or_else(|| AppError::msg("MCP not found in library"))?;
        let old_name = entry.name.clone();
        if prepared.name != old_name {
            if current
                .assets
                .iter()
                .any(|asset| asset.kind == AssetKind::Mcp && asset.name == prepared.name)
            {
                return Err(AppError::msg(catalog::exists_message(
                    AssetKind::Mcp,
                    &prepared.name,
                )));
            }
            let state = store.get()?;
            for agent in &state.agents {
                if toggle_checked(&agent.toggles, asset_id) {
                    apply::mcp_key_blocked(&agent.kind, &agent.runtime, None, &prepared.name)?;
                }
            }
            for project in &state.projects {
                for binding in &project.agents {
                    if toggle_checked(&binding.toggles, asset_id) {
                        apply::mcp_key_blocked(
                            &binding.kind,
                            &project.runtime,
                            Some(Path::new(&project.path)),
                            &prepared.name,
                        )?;
                    }
                }
            }
        }
        let (_dest, previous, _new_name) =
            import_asset::rewrite_mcp_asset(&repo_path, asset_id, &manifest)?;
        if previous != prepared.name {
            let asset_id = asset_id.to_string();
            return store.update(|state| {
                let assets = scan::scan_repo(&repo_path)?;
                let targets = checked_toggle_targets(state, &asset_id);
                let drops: Vec<(AgentKind, Runtime, Option<PathBuf>)> = targets
                    .iter()
                    .filter_map(|req| match req.scope.as_str() {
                        "agent" => state
                            .agents
                            .iter()
                            .find(|agent| agent.id == req.target_id)
                            .map(|agent| (agent.kind.clone(), agent.runtime.clone(), None)),
                        "project" => {
                            let kind = req.agent_kind.clone()?;
                            state
                                .projects
                                .iter()
                                .find(|project| project.id == req.target_id)
                                .map(|project| {
                                    (
                                        kind,
                                        project.runtime.clone(),
                                        Some(PathBuf::from(&project.path)),
                                    )
                                })
                        }
                        _ => None,
                    })
                    .collect();
                for (kind, runtime, project) in drops {
                    apply::drop_managed_mcp(&kind, &runtime, project.as_deref(), &previous)?;
                }
                for mut req in targets {
                    req.enabled = true;
                    req.asset_id = asset_id.clone();
                    apply_toggle_request(state, &repo_path, &assets, &req)?;
                }
                Ok(LibraryMutation {
                    assets: scan::scan_repo(&repo_path)?,
                    state: state.clone(),
                })
            });
        }
        return resync_checked_asset(store, &repo_path, asset_id);
    }

    let dest = import_asset::save_mcp(&manifest, replace)?;
    let assets = scan::scan_repo(&repo_path)?;
    let relative = dest
        .strip_prefix(&repo_path)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| {
            format!(
                "mcp/{}",
                dest.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        });
    let created = assets
        .iter()
        .find(|asset| asset.relative_path.replace('\\', "/") == relative)
        .map(|asset| asset.id.clone())
        .ok_or_else(|| AppError::msg("MCP not found in library"))?;
    resync_checked_asset(store, &repo_path, &created)
}

/// Re-apply an asset to every agent/project that currently has it checked.
fn resync_checked_asset(
    store: State<'_, StateStore>,
    repo_path: &PathBuf,
    asset_id: &str,
) -> AppResult<LibraryMutation> {
    let assets = scan::scan_repo(repo_path)?;
    store.update(|state| {
        let mut targets = checked_toggle_targets(state, asset_id);
        for req in &mut targets {
            req.enabled = true;
        }
        for req in targets {
            apply_toggle_request(state, repo_path, &assets, &req)?;
        }
        Ok(LibraryMutation {
            assets: scan::scan_repo(repo_path)?,
            state: state.clone(),
        })
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_mcp(store: State<'_, StateStore>, asset_id: String) -> AppResult<McpManifest> {
    let repo = store.repo_path()?;
    let assets = scan::scan_repo(&repo)?;
    let asset = assets
        .iter()
        .find(|a| a.id == asset_id.trim())
        .ok_or_else(|| AppError::msg("MCP not found in library"))?;
    if asset.kind != AssetKind::Mcp {
        return Err(AppError::msg("Not an MCP asset"));
    }
    scan::load_mcp_manifest(&repo, &asset.relative_path)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_skill_md(store: State<'_, StateStore>, asset_id: String) -> AppResult<String> {
    let repo = store.repo_path()?;
    let assets = scan::scan_repo(&repo)?;
    let asset = skill_asset(&assets, &asset_id)?;
    import_asset::read_skill_md(&repo.join(&asset.relative_path))
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_skill_md(
    store: State<'_, StateStore>,
    asset_id: String,
    content: String,
) -> AppResult<LibraryMutation> {
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    let asset = skill_asset(&assets, &asset_id)?;
    import_asset::write_skill_md(&repo_path.join(&asset.relative_path), &content)?;
    resync_checked_asset(store, &repo_path, &asset.id)
}

fn skill_asset<'a>(assets: &'a [AssetInfo], asset_id: &str) -> AppResult<&'a AssetInfo> {
    let asset = assets
        .iter()
        .find(|asset| asset.id == asset_id.trim())
        .ok_or_else(|| AppError::msg("Skill not found in library"))?;
    if asset.kind != AssetKind::Skill {
        return Err(AppError::msg("Not a skill"));
    }
    Ok(asset)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_rule(store: State<'_, StateStore>, content: String) -> AppResult<Vec<AssetInfo>> {
    import_asset::save_rule(&content)?;
    let repo = store.repo_path()?;
    scan::scan_repo(&repo)
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_rule(
    store: State<'_, StateStore>,
    asset_id: String,
    content: String,
) -> AppResult<LibraryMutation> {
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    let asset = assets
        .iter()
        .find(|a| a.id == asset_id.trim())
        .ok_or_else(|| AppError::msg("Rule not found in library"))?;
    if asset.kind != AssetKind::Rule {
        return Err(AppError::msg("Not a rule"));
    }
    let path = repo_path.join(&asset.relative_path);
    import_asset::replace_rule_file(&path, &content)?;
    resync_checked_asset(store, &repo_path, &asset.id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_project(store: State<'_, StateStore>, path: String) -> AppResult<AppState> {
    let (runtime, project_path) = crate::path_util::parse_project_path(&path)?;
    let runtime = match runtime {
        Runtime::Wsl { distro } => {
            let canonical = runtime::list_wsl_distros()?
                .into_iter()
                .find(|item| item.eq_ignore_ascii_case(&distro))
                .ok_or_else(|| AppError::msg(format!("WSL distro not found: {distro}")))?;
            Runtime::Wsl { distro: canonical }
        }
        other => other,
    };
    let path_buf = PathBuf::from(&project_path);
    if !runtime::path_is_dir(&path_buf, &runtime)? {
        return Err(AppError::msg("Project folder does not exist"));
    }
    let name = project_name_from_path(&path_buf);
    store.update(move |state| {
        if state
            .projects
            .iter()
            .any(|proj| proj.runtime == runtime && proj.path == project_path)
        {
            return Err(AppError::msg("Project already added"));
        }
        let project = ProjectTarget {
            id: Uuid::new_v4().to_string(),
            runtime,
            path: project_path,
            name,
            agents: Vec::new(),
        };
        state.projects.push(project);
        Ok(state.clone())
    })
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct NewAgent {
    pub kind: AgentKind,
    pub runtime: Runtime,
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_agents(store: State<'_, StateStore>, agents: Vec<NewAgent>) -> AppResult<AppState> {
    let selections: Vec<(AgentKind, Runtime)> = agents
        .into_iter()
        .map(|agent| (agent.kind, agent.runtime))
        .collect();
    store.update(|state| {
        insert_agents(state, &selections);
        Ok(state.clone())
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn remove_agent(store: State<'_, StateStore>, id: String) -> AppResult<AppState> {
    store.update(|state| {
        state.agents.retain(|agent| agent.id != id);
        Ok(state.clone())
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn remove_project(store: State<'_, StateStore>, id: String) -> AppResult<AppState> {
    store.update(|state| {
        state.projects.retain(|p| p.id != id);
        Ok(state.clone())
    })
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ToggleRequest {
    pub scope: String, // "agent" | "project"
    pub target_id: String,
    pub asset_id: String,
    pub enabled: bool,
    /// Required for project scope; ignored for agents.
    #[serde(default)]
    pub agent_kind: Option<AgentKind>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LibraryMutation {
    pub assets: Vec<AssetInfo>,
    pub state: AppState,
}

fn toggle_checked(
    toggles: &std::collections::HashMap<String, AssetToggle>,
    asset_id: &str,
) -> bool {
    toggles.get(asset_id).map(|t| t.enabled).unwrap_or(false)
}

/// Targets that currently have this asset checked — used when library disables globally.
fn checked_toggle_targets(state: &AppState, asset_id: &str) -> Vec<ToggleRequest> {
    let mut out = Vec::new();
    for agent in &state.agents {
        if toggle_checked(&agent.toggles, asset_id) {
            out.push(ToggleRequest {
                scope: "agent".into(),
                target_id: agent.id.clone(),
                asset_id: asset_id.to_string(),
                enabled: false,
                agent_kind: None,
            });
        }
    }
    for project in &state.projects {
        for binding in &project.agents {
            if toggle_checked(&binding.toggles, asset_id) {
                out.push(ToggleRequest {
                    scope: "project".into(),
                    target_id: project.id.clone(),
                    asset_id: asset_id.to_string(),
                    enabled: false,
                    agent_kind: Some(binding.kind.clone()),
                });
            }
        }
    }
    out
}

fn clear_asset_toggles(state: &mut AppState, asset_id: &str) {
    for agent in &mut state.agents {
        agent.toggles.remove(asset_id);
    }
    for project in &mut state.projects {
        for binding in &mut project.agents {
            binding.toggles.remove(asset_id);
        }
    }
    state.library_enabled.remove(asset_id);
    state.rule_order.retain(|id| id != asset_id);
}

fn delete_asset_files(repo: &PathBuf, asset: &AssetInfo) -> AppResult<()> {
    let path = repo.join(&asset.relative_path);
    if !path.exists() {
        return Ok(());
    }
    if path.is_dir() {
        std::fs::remove_dir_all(&path)?;
    } else {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_external_assets(
    store: State<'_, StateStore>,
    scope: String,
    target_id: String,
    agent_kind: Option<AgentKind>,
) -> AppResult<Vec<ExternalAsset>> {
    let started = std::time::Instant::now();
    let state = store.get()?;
    let result = match scope.as_str() {
        "agent" => {
            let agent = state
                .agents
                .iter()
                .find(|a| a.id == target_id)
                .ok_or_else(|| AppError::msg("Agent not found"))?;
            discover::list_external(&agent.kind, &agent.runtime)
        }
        "project" => {
            let project = state
                .projects
                .iter()
                .find(|p| p.id == target_id)
                .ok_or_else(|| AppError::msg("Project not found"))?;
            let kind = agent_kind.ok_or_else(|| AppError::msg("agent_kind required"))?;
            discover::list_project_installed(&kind, &project.runtime, Path::new(&project.path))
        }
        _ => Err(AppError::msg("Invalid scope")),
    };
    let found = result.as_ref().map(|assets| assets.len()).unwrap_or(0);
    log_took(
        "list_external_assets",
        started,
        &format!(" ({scope}, {found} assets)"),
    );
    result
}

#[tauri::command(rename_all = "snake_case")]
pub fn toggle_asset(store: State<'_, StateStore>, req: ToggleRequest) -> AppResult<AppState> {
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    store.update(|state| {
        apply_toggle_request(state, &repo_path, &assets, &req)?;
        Ok(state.clone())
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_library_asset_enabled(
    store: State<'_, StateStore>,
    asset_id: String,
    enabled: bool,
) -> AppResult<AppState> {
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    if !assets.iter().any(|a| a.id == asset_id) {
        return Err(AppError::msg("Asset not found in ~/.agent-sync"));
    }
    store.update(|state| {
        state.library_enabled.insert(asset_id.clone(), enabled);
        // Global off: force uncheck + disable everywhere this asset is in use.
        // Global on: only unlock; agents/projects must opt in again.
        if !enabled {
            let targets = checked_toggle_targets(state, &asset_id);
            for req in targets {
                apply_toggle_request(state, &repo_path, &assets, &req)?;
            }
        }
        Ok(state.clone())
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_library_asset(
    store: State<'_, StateStore>,
    asset_id: String,
) -> AppResult<LibraryMutation> {
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    let asset = assets
        .iter()
        .find(|a| a.id == asset_id)
        .cloned()
        .ok_or_else(|| AppError::msg("Asset not found in ~/.agent-sync"))?;

    store.update(|state| {
        let targets = checked_toggle_targets(state, &asset_id);
        for req in targets {
            apply_toggle_request(state, &repo_path, &assets, &req)?;
        }
        clear_asset_toggles(state, &asset_id);
        delete_asset_files(&repo_path, &asset)?;
        catalog::remove(&repo_path, &asset_id)?;
        let assets = scan::scan_repo(&repo_path)?;
        Ok(LibraryMutation {
            assets,
            state: state.clone(),
        })
    })
}

fn apply_toggle_request(
    state: &mut AppState,
    repo_path: &PathBuf,
    assets: &[AssetInfo],
    req: &ToggleRequest,
) -> AppResult<()> {
    let asset = assets
        .iter()
        .find(|a| a.id == req.asset_id)
        .ok_or_else(|| AppError::msg("Asset not found in ~/.agent-sync"))?
        .clone();

    if req.enabled && !state.is_library_enabled(&req.asset_id) {
        return Err(AppError::msg(
            "Asset is disabled in the library; enable it there before using it on an agent or project.",
        ));
    }

    match req.scope.as_str() {
        "agent" => apply_agent_toggle(state, repo_path, assets, &asset, req),
        "project" => apply_project_toggle(state, repo_path, &asset, req),
        _ => Err(AppError::msg("Invalid scope")),
    }
}

/// Write a project-level skill/MCP copy for one agent kind.
fn apply_project_toggle(
    state: &mut AppState,
    repo_path: &PathBuf,
    asset: &AssetInfo,
    req: &ToggleRequest,
) -> AppResult<()> {
    if asset.kind == AssetKind::Rule {
        return Err(AppError::msg("Rules only apply to agents, not projects."));
    }
    let kind = req
        .agent_kind
        .clone()
        .ok_or_else(|| AppError::msg("agent_kind required for project scope"))?;
    let (project_runtime, project_path) = {
        let project = state
            .projects
            .iter()
            .find(|project| project.id == req.target_id)
            .ok_or_else(|| AppError::msg("Project not found"))?;
        (project.runtime.clone(), PathBuf::from(&project.path))
    };

    // A globally enabled asset already covers this project; the project row is read-only.
    if req.enabled && global_agent_enabled(state, &kind, &project_runtime, &req.asset_id) {
        return Ok(());
    }

    let result = if !runtime::path_is_dir(&project_path, &project_runtime)? {
        AssetToggle {
            enabled: req.enabled,
            status: ApplyStatus::Error,
            message: Some(format!(
                "Project folder not found: {}",
                project_path.display()
            )),
            code: Some(status_code::PROJECT_MISSING.into()),
        }
    } else {
        apply::apply_asset(
            repo_path,
            asset,
            &kind,
            &project_runtime,
            Some(&project_path),
            req.enabled,
        )
    };

    let project = state
        .projects
        .iter_mut()
        .find(|project| project.id == req.target_id)
        .ok_or_else(|| AppError::msg("Project not found"))?;
    let binding = match project
        .agents
        .iter_mut()
        .find(|binding| binding.kind == kind)
    {
        Some(binding) => binding,
        None => {
            if !req.enabled {
                return Ok(());
            }
            project.agents.push(ProjectAgentBinding {
                kind,
                toggles: Default::default(),
            });
            project
                .agents
                .last_mut()
                .ok_or_else(|| AppError::msg("Project binding not found"))?
        }
    };
    binding.toggles.insert(req.asset_id.clone(), result);
    Ok(())
}

fn global_agent_enabled(
    state: &AppState,
    kind: &AgentKind,
    runtime: &Runtime,
    asset_id: &str,
) -> bool {
    state.agents.iter().any(|agent| {
        agent.kind == *kind && agent.runtime == *runtime && toggle_checked(&agent.toggles, asset_id)
    })
}

fn apply_agent_toggle(
    state: &mut AppState,
    repo_path: &PathBuf,
    assets: &[AssetInfo],
    asset: &AssetInfo,
    req: &ToggleRequest,
) -> AppResult<()> {
    let agent = state
        .agents
        .iter()
        .find(|a| a.id == req.target_id)
        .ok_or_else(|| AppError::msg("Agent not found"))?;
    let agent_kind = agent.kind.clone();
    let runtime = agent.runtime.clone();

    if asset.kind == AssetKind::Rule {
        if agent_kind == AgentKind::Codex {
            let skipped = AssetToggle {
                enabled: req.enabled,
                status: ApplyStatus::Skipped,
                message: Some("Codex has no global rules file.".into()),
                code: Some(status_code::CODEX_NO_RULES_FILE.into()),
            };
            let agent = state
                .agents
                .iter_mut()
                .find(|a| a.id == req.target_id)
                .ok_or_else(|| AppError::msg("Agent not found"))?;
            agent.toggles.insert(req.asset_id.clone(), skipped);
            return Ok(());
        }

        let existing_toggles = state
            .agents
            .iter()
            .find(|a| a.id == req.target_id)
            .map(|a| a.toggles.clone())
            .unwrap_or_default();

        let mut enabled_rules: Vec<AssetInfo> = assets
            .iter()
            .filter(|a| a.kind == AssetKind::Rule)
            .filter(|a| {
                if a.id == req.asset_id {
                    req.enabled
                } else {
                    existing_toggles
                        .get(&a.id)
                        .map(|t| t.enabled && t.status == ApplyStatus::On)
                        .unwrap_or(false)
                }
            })
            .cloned()
            .collect();
        apply::sort_rules(&mut enabled_rules, &state.rule_order);

        // Cursor native and WSL share one checked set. Nothing is written to disk.
        let targets: Vec<(String, Runtime)> = if agent_kind == AgentKind::Cursor {
            state
                .agents
                .iter()
                .filter(|agent| agent.kind == AgentKind::Cursor)
                .map(|agent| (agent.id.clone(), agent.runtime.clone()))
                .collect()
        } else {
            vec![(req.target_id.clone(), runtime)]
        };

        let mut outcomes = Vec::with_capacity(targets.len());
        for (_, target_runtime) in &targets {
            let home = if agent_kind == AgentKind::Cursor {
                None
            } else {
                Some(agent_home(target_runtime)?)
            };
            outcomes.push(apply::apply_rules_merge(
                repo_path,
                &agent_kind,
                target_runtime,
                home.as_deref(),
                &enabled_rules,
            )?);
        }

        let enabled_ids: std::collections::HashSet<_> =
            enabled_rules.iter().map(|a| a.id.clone()).collect();
        for (index, result) in outcomes.into_iter().enumerate() {
            let agent = state
                .agents
                .iter_mut()
                .find(|a| a.id == targets[index].0)
                .ok_or_else(|| AppError::msg("Agent not found"))?;
            for asset in assets.iter().filter(|asset| asset.kind == AssetKind::Rule) {
                if result.status == ApplyStatus::Skipped {
                    if asset.id == req.asset_id || enabled_ids.contains(&asset.id) {
                        agent.toggles.insert(
                            asset.id.clone(),
                            AssetToggle {
                                enabled: enabled_ids.contains(&asset.id)
                                    || (asset.id == req.asset_id && req.enabled),
                                status: ApplyStatus::Skipped,
                                message: result.message.clone(),
                                code: result.code.clone(),
                            },
                        );
                    }
                } else if enabled_ids.contains(&asset.id) {
                    agent.toggles.insert(
                        asset.id.clone(),
                        AssetToggle {
                            enabled: true,
                            status: ApplyStatus::On,
                            message: result.message.clone(),
                            code: result.code.clone(),
                        },
                    );
                } else if asset.id == req.asset_id || agent.toggles.contains_key(&asset.id) {
                    agent.toggles.insert(
                        asset.id.clone(),
                        AssetToggle {
                            enabled: false,
                            status: ApplyStatus::Off,
                            message: None,
                            code: None,
                        },
                    );
                }
            }
        }
        return Ok(());
    }

    let result: AssetToggle =
        apply::apply_asset(repo_path, asset, &agent_kind, &runtime, None, req.enabled);
    let agent = state
        .agents
        .iter_mut()
        .find(|a| a.id == req.target_id)
        .ok_or_else(|| AppError::msg("Agent not found"))?;
    agent.toggles.insert(req.asset_id.clone(), result);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn read_merged_rule(
    store: State<'_, StateStore>,
    scope: String,
    target_id: String,
) -> AppResult<RuleFileView> {
    if scope != "agent" {
        return Err(AppError::msg("Rules only apply to agents, not projects."));
    }
    let state = store.get()?;
    let agent = state
        .agents
        .iter()
        .find(|a| a.id == target_id)
        .ok_or_else(|| AppError::msg("Agent not found"))?;
    let home = agent_home(&agent.runtime)?;
    apply::read_merged_rule(&agent.kind, &agent.runtime, &home)
}

#[tauri::command(rename_all = "snake_case")]
pub fn reorder_rules(
    store: State<'_, StateStore>,
    asset_ids: Vec<String>,
) -> AppResult<LibraryMutation> {
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    store.update(|state| {
        state.rule_order = apply::normalize_rule_order(&assets, &asset_ids);
        reapply_enabled_rules(state, &repo_path, &assets)?;
        Ok(LibraryMutation {
            assets: assets.clone(),
            state: state.clone(),
        })
    })
}

struct RuleApplyTarget {
    target_id: String,
    kind: AgentKind,
    runtime: Runtime,
}

fn rule_apply_targets(state: &AppState) -> Vec<RuleApplyTarget> {
    state
        .agents
        .iter()
        .map(|agent| RuleApplyTarget {
            target_id: agent.id.clone(),
            kind: agent.kind.clone(),
            runtime: agent.runtime.clone(),
        })
        .collect()
}

fn toggles_for(
    state: &AppState,
    target: &RuleApplyTarget,
) -> std::collections::HashMap<String, AssetToggle> {
    state
        .agents
        .iter()
        .find(|agent| agent.id == target.target_id)
        .map(|agent| agent.toggles.clone())
        .unwrap_or_default()
}

fn toggles_mut<'a>(
    state: &'a mut AppState,
    target: &RuleApplyTarget,
) -> Option<&'a mut std::collections::HashMap<String, AssetToggle>> {
    state
        .agents
        .iter_mut()
        .find(|agent| agent.id == target.target_id)
        .map(|agent| &mut agent.toggles)
}

/// Rewrite merged rule files that are already on, using the saved library order.
fn reapply_enabled_rules(
    state: &mut AppState,
    repo: &PathBuf,
    assets: &[AssetInfo],
) -> AppResult<()> {
    let order = state.rule_order.clone();
    let targets = rule_apply_targets(state);
    for target in targets {
        if target.kind == AgentKind::Codex {
            continue;
        }
        let toggles = toggles_for(state, &target);
        let mut enabled: Vec<AssetInfo> = assets
            .iter()
            .filter(|asset| asset.kind == AssetKind::Rule)
            .filter(|asset| {
                toggles
                    .get(&asset.id)
                    .map(|toggle| toggle.enabled && toggle.status == ApplyStatus::On)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if enabled.is_empty() {
            continue;
        }
        apply::sort_rules(&mut enabled, &order);
        let home = if target.kind == AgentKind::Cursor {
            None
        } else {
            Some(agent_home(&target.runtime)?)
        };
        let result = apply::apply_rules_merge(
            repo,
            &target.kind,
            &target.runtime,
            home.as_deref(),
            &enabled,
        )?;
        if let Some(slot) = toggles_mut(state, &target) {
            for rule in &enabled {
                if let Some(toggle) = slot.get_mut(&rule.id) {
                    toggle.status = result.status.clone();
                    toggle.message = result.message.clone();
                    toggle.code = result.code.clone();
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod project_toggle_tests {
    use super::*;
    use crate::models::{AgentTarget, ProjectAgentBinding, ProjectTarget};
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;

    fn repo_with_assets() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("skills/demo")).unwrap();
        fs::write(dir.path().join("skills/demo/SKILL.md"), "# demo\n").unwrap();
        fs::create_dir_all(dir.path().join("mcp")).unwrap();
        fs::write(
            dir.path().join("mcp/demo.json"),
            r#"{"name":"demo","command":"echo","args":["ok"]}"#,
        )
        .unwrap();
        dir
    }

    fn skill_asset() -> AssetInfo {
        AssetInfo {
            id: "skill:demo".into(),
            name: "demo".into(),
            kind: AssetKind::Skill,
            relative_path: "skills/demo".into(),
            auth_type: None,
            detail: None,
        }
    }

    fn mcp_asset() -> AssetInfo {
        AssetInfo {
            id: "mcp:demo".into(),
            name: "demo".into(),
            kind: AssetKind::Mcp,
            relative_path: "mcp/demo.json".into(),
            auth_type: None,
            detail: None,
        }
    }

    fn rule_asset() -> AssetInfo {
        AssetInfo {
            id: "rule:demo".into(),
            name: "demo".into(),
            kind: AssetKind::Rule,
            relative_path: "rules/demo.md".into(),
            auth_type: None,
            detail: None,
        }
    }

    fn project_state(path: &Path) -> AppState {
        AppState {
            projects: vec![ProjectTarget {
                id: "p1".into(),
                runtime: Runtime::Native,
                path: path.to_string_lossy().to_string(),
                name: "p1".into(),
                agents: Vec::new(),
            }],
            ..Default::default()
        }
    }

    fn toggle(
        state: &mut AppState,
        repo: &Path,
        asset: &AssetInfo,
        kind: AgentKind,
        enabled: bool,
    ) -> AppResult<()> {
        apply_toggle_request(
            state,
            &repo.to_path_buf(),
            std::slice::from_ref(asset),
            &ToggleRequest {
                scope: "project".into(),
                target_id: "p1".into(),
                asset_id: asset.id.clone(),
                enabled,
                agent_kind: Some(kind),
            },
        )
    }

    #[test]
    fn project_skill_toggle_copies_and_removes_managed_skill() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());
        let asset = skill_asset();

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap();
        let skill_dir = project.path().join(".cursor/skills/demo");
        let raw = fs::read_to_string(skill_dir.join("SKILL.md")).unwrap();
        assert!(crate::frontmatter::has_agent_sync_marker(&raw));
        let binding = state.projects[0]
            .agents
            .iter()
            .find(|binding| binding.kind == AgentKind::Cursor)
            .unwrap();
        assert!(binding.toggles[&asset.id].enabled);

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, false).unwrap();
        assert!(!skill_dir.exists());
    }

    #[test]
    fn project_skill_skips_unmanaged_target() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());
        let asset = skill_asset();
        let target = project.path().join(".cursor/skills/demo");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("SKILL.md"), "# mine\n").unwrap();

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap();
        assert_eq!(
            fs::read_to_string(target.join("SKILL.md")).unwrap(),
            "# mine\n"
        );
        let binding = state.projects[0]
            .agents
            .iter()
            .find(|binding| binding.kind == AgentKind::Cursor)
            .unwrap();
        assert_eq!(binding.toggles[&asset.id].status, ApplyStatus::Skipped);

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, false).unwrap();
        assert!(target.join("SKILL.md").exists());
    }

    #[test]
    fn project_mcp_toggle_writes_and_removes_managed_entry() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());
        let asset = mcp_asset();

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap();
        let cfg = project.path().join(".cursor/mcp.json");
        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(
            value["mcpServers"]["demo"]["_agentSync"],
            serde_json::json!(true)
        );

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, false).unwrap();
        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(value["mcpServers"].get("demo").is_none());
    }

    #[test]
    fn project_rejects_rules() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());

        let err = toggle(
            &mut state,
            repo.path(),
            &rule_asset(),
            AgentKind::Claude,
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("only apply to agents"));
        assert!(state.projects[0].agents.is_empty());
    }

    #[test]
    fn project_enable_respects_library_switch() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());
        let asset = mcp_asset();
        state.library_enabled.insert(asset.id.clone(), false);

        let err = toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap_err();
        assert!(err.to_string().contains("disabled in the library"));
        assert!(state.projects[0].agents.is_empty());
    }

    #[test]
    fn project_enable_is_ignored_when_global_agent_has_it() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());
        let asset = skill_asset();
        state.agents.push(AgentTarget {
            id: "a1".into(),
            kind: AgentKind::Cursor,
            runtime: Runtime::Native,
            toggles: HashMap::from([(
                asset.id.clone(),
                AssetToggle {
                    enabled: true,
                    status: ApplyStatus::On,
                    message: None,
                    code: None,
                },
            )]),
        });

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap();
        assert!(state.projects[0].agents.is_empty());
        assert!(!project.path().join(".cursor/skills/demo").exists());
    }

    #[test]
    fn project_toggle_ignores_global_state_from_other_runtime() {
        let repo = repo_with_assets();
        let project = tempfile::tempdir().unwrap();
        let mut state = project_state(project.path());
        let asset = skill_asset();
        state.agents.push(AgentTarget {
            id: "a1".into(),
            kind: AgentKind::Cursor,
            runtime: Runtime::Wsl {
                distro: "Ubuntu".into(),
            },
            toggles: HashMap::from([(
                asset.id.clone(),
                AssetToggle {
                    enabled: true,
                    status: ApplyStatus::On,
                    message: None,
                    code: None,
                },
            )]),
        });

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap();
        assert!(project
            .path()
            .join(".cursor/skills/demo/SKILL.md")
            .is_file());
    }

    #[test]
    fn project_toggle_reports_missing_folder_without_recreating_it() {
        let repo = repo_with_assets();
        let parent = tempfile::tempdir().unwrap();
        let missing = parent.path().join("gone");
        let mut state = project_state(&missing);
        let asset = skill_asset();

        toggle(&mut state, repo.path(), &asset, AgentKind::Cursor, true).unwrap();
        assert!(!missing.exists());
        let binding = state.projects[0]
            .agents
            .iter()
            .find(|binding| binding.kind == AgentKind::Cursor)
            .unwrap();
        assert_eq!(binding.toggles[&asset.id].status, ApplyStatus::Error);
        assert!(binding.toggles[&asset.id]
            .message
            .as_deref()
            .is_some_and(|message| message.contains("Project folder not found")));
        assert_eq!(
            binding.toggles[&asset.id].code.as_deref(),
            Some(status_code::PROJECT_MISSING)
        );
    }

    #[test]
    fn checked_targets_include_project_bindings() {
        let mut state = project_state(Path::new("C:/work/p"));
        state.projects[0].agents.push(ProjectAgentBinding {
            kind: AgentKind::Pi,
            toggles: HashMap::from([(
                "mcp:demo".to_string(),
                AssetToggle {
                    enabled: true,
                    status: ApplyStatus::On,
                    message: None,
                    code: None,
                },
            )]),
        });

        let targets = checked_toggle_targets(&state, "mcp:demo");
        assert!(targets.iter().any(|req| {
            req.scope == "project"
                && req.target_id == "p1"
                && req.agent_kind == Some(AgentKind::Pi)
                && !req.enabled
        }));
    }
}
