use crate::apply::{self, project_name_from_path};
use crate::catalog;
use crate::discover::{self, ExternalAsset};
use crate::error::{AppError, AppResult};
use crate::import_asset;
use crate::models::{
    AgentKind, AgentTarget, AppState, ApplyStatus, AssetInfo, AssetKind, AssetToggle, McpManifest,
    PlatformInfo, ProjectAgentBinding, ProjectTarget, RuleFileView, Runtime,
};
use crate::runtime;
use crate::scan;
use crate::state_store::StateStore;
use std::path::{Path, PathBuf};
use tauri::State;
use uuid::Uuid;

#[tauri::command(rename_all = "snake_case")]
pub fn get_platform() -> PlatformInfo {
    PlatformInfo {
        os: std::env::consts::OS.to_string(),
        is_windows: cfg!(windows),
        wsl_available: runtime::wsl_available(),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_wsl_distros() -> AppResult<Vec<String>> {
    runtime::list_wsl_distros()
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_state(store: State<'_, StateStore>) -> AppResult<AppState> {
    store.get()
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

/// Project files live in the project folder. Runtime only picks a global home.
fn project_file_runtime() -> Runtime {
    Runtime::Native
}

fn find_project_binding<'a>(
    project: &'a ProjectTarget,
    kind: &AgentKind,
) -> Option<&'a ProjectAgentBinding> {
    project.agents.iter().find(|binding| binding.kind == *kind)
}

fn find_project_binding_mut<'a>(
    project: &'a mut ProjectTarget,
    kind: &AgentKind,
) -> Option<&'a mut ProjectAgentBinding> {
    project
        .agents
        .iter_mut()
        .find(|binding| binding.kind == *kind)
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
                path: "/tmp/p".into(),
                name: "p".into(),
                agents: Vec::new(),
            }],
            ..Default::default()
        };
        insert_agents(
            &mut state,
            &[(AgentKind::Pi, Runtime::Native)],
        );
        assert_eq!(state.agents.len(), 1);
        assert_eq!(state.agents[0].kind, AgentKind::Pi);
        assert!(state.projects[0].agents.is_empty());

        insert_agents(
            &mut state,
            &[(AgentKind::Pi, Runtime::Native)],
        );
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
    let repo = store.repo_path()?;
    scan::scan_repo(&repo)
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
    import_asset::import_mcp(&source, replace)?;
    let repo = store.repo_path()?;
    scan::scan_repo(&repo)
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
            if current.assets.iter().any(|asset| {
                asset.kind == AssetKind::Mcp && asset.name == prepared.name
            }) {
                return Err(AppError::msg(catalog::exists_message(
                    AssetKind::Mcp,
                    &prepared.name,
                )));
            }
            let state = store.get()?;
            for agent in &state.agents {
                if toggle_checked(&agent.toggles, asset_id) {
                    apply::agent_mcp_key_blocked(&agent.kind, &agent.runtime, &prepared.name)?;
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
                let drops: Vec<_> = targets
                    .iter()
                    .filter_map(|req| {
                        state
                            .agents
                            .iter()
                            .find(|agent| agent.id == req.target_id)
                            .map(|agent| (agent.kind.clone(), agent.runtime.clone()))
                    })
                    .collect();
                for (kind, runtime) in drops {
                    apply::drop_managed_agent_mcp(&kind, &runtime, &previous)?;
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
    let p = PathBuf::from(path.trim());
    if !p.exists() {
        return Err(AppError::msg("Project folder does not exist"));
    }
    let path_str = p.to_string_lossy().to_string();
    store.update(|state| {
        if state.projects.iter().any(|proj| proj.path == path_str) {
            return Err(AppError::msg("Project already added"));
        }
        let project = ProjectTarget {
            id: Uuid::new_v4().to_string(),
            path: path_str.clone(),
            name: project_name_from_path(&p),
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
            });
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
    let state = store.get()?;
    let (kind, runtime, project) = match scope.as_str() {
        "agent" => {
            let agent = state
                .agents
                .iter()
                .find(|a| a.id == target_id)
                .ok_or_else(|| AppError::msg("Agent not found"))?;
            (
                agent.kind.clone(),
                agent.runtime.clone(),
                None::<PathBuf>,
            )
        }
        "project" => {
            let project = state
                .projects
                .iter()
                .find(|p| p.id == target_id)
                .ok_or_else(|| AppError::msg("Project not found"))?;
            let kind = agent_kind.ok_or_else(|| AppError::msg("agent_kind required"))?;
            return discover::list_project_installed(&kind, Path::new(&project.path));
        }
        _ => return Err(AppError::msg("Invalid scope")),
    };
    discover::list_external(&kind, &runtime, project.as_deref())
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

    if req.scope == "project" {
        return Err(AppError::msg("Projects do not take toggles."));
    }

    if req.enabled && !state.is_library_enabled(&req.asset_id) {
        return Err(AppError::msg(
            "Asset is disabled in the library; enable it there before using it on an agent.",
        ));
    }

    if req.scope != "agent" {
        return Err(AppError::msg("Invalid scope"));
    }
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
                message: Some(
                    "Codex has no global rules file."
                        .into(),
                ),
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
            outcomes.push(apply::apply_rules_merge(
                repo_path,
                &agent_kind,
                target_runtime,
                None,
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
                        },
                    );
                } else if asset.id == req.asset_id || agent.toggles.contains_key(&asset.id) {
                    agent.toggles.insert(
                        asset.id.clone(),
                        AssetToggle {
                            enabled: false,
                            status: ApplyStatus::Off,
                            message: None,
                        },
                    );
                }
            }
        }
        return Ok(());
    }

    let result: AssetToggle = apply::apply_asset(
        repo_path,
        &asset,
        &agent_kind,
        &runtime,
        None,
        req.enabled,
    );
    let agent = state
        .agents
        .iter_mut()
        .find(|a| a.id == req.target_id)
        .ok_or_else(|| AppError::msg("Agent not found"))?;
    agent.toggles.insert(req.asset_id.clone(), result);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn asset_destination(
    store: State<'_, StateStore>,
    scope: String,
    target_id: String,
    agent_kind: Option<AgentKind>,
    asset_id: String,
) -> AppResult<String> {
    let state = store.get()?;
    let repo_path = store.repo_path()?;
    let assets = scan::scan_repo(&repo_path)?;
    let asset = assets
        .iter()
        .find(|a| a.id == asset_id)
        .ok_or_else(|| AppError::msg("Asset not found"))?;

    let (kind, runtime, project) = match scope.as_str() {
        "agent" => {
            let agent = state
                .agents
                .iter()
                .find(|a| a.id == target_id)
                .ok_or_else(|| AppError::msg("Agent not found"))?;
            (agent.kind.clone(), agent.runtime.clone(), None)
        }
        "project" => {
            let project = state
                .projects
                .iter()
                .find(|p| p.id == target_id)
                .ok_or_else(|| AppError::msg("Project not found"))?;
            let kind = agent_kind.ok_or_else(|| AppError::msg("agent_kind required"))?;
            find_project_binding(project, &kind)
                .ok_or_else(|| AppError::msg("binding not found"))?;
            (
                kind,
                project_file_runtime(),
                Some(PathBuf::from(&project.path)),
            )
        }
        _ => return Err(AppError::msg("Invalid scope")),
    };

    apply::destination_for(
        &repo_path,
        asset,
        &kind,
        &runtime,
        project.as_deref(),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub fn read_merged_rule(
    store: State<'_, StateStore>,
    scope: String,
    target_id: String,
    agent_kind: Option<AgentKind>,
) -> AppResult<RuleFileView> {
    let state = store.get()?;
    let (kind, runtime, project) = match scope.as_str() {
        "agent" => {
            let agent = state
                .agents
                .iter()
                .find(|a| a.id == target_id)
                .ok_or_else(|| AppError::msg("Agent not found"))?;
            (agent.kind.clone(), agent.runtime.clone(), None)
        }
        "project" => {
            let project = state
                .projects
                .iter()
                .find(|p| p.id == target_id)
                .ok_or_else(|| AppError::msg("Project not found"))?;
            let kind = agent_kind.ok_or_else(|| AppError::msg("agent_kind required"))?;
            find_project_binding(project, &kind)
                .ok_or_else(|| AppError::msg("Project agent binding not found"))?;
            (
                kind,
                project_file_runtime(),
                Some(PathBuf::from(&project.path)),
            )
        }
        _ => return Err(AppError::msg("Invalid scope")),
    };
    apply::read_merged_rule(&kind, &runtime, project.as_deref())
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
    scope: &'static str,
    target_id: String,
    kind: AgentKind,
    runtime: Runtime,
    project: Option<PathBuf>,
}

fn rule_apply_targets(state: &AppState) -> Vec<RuleApplyTarget> {
    state
        .agents
        .iter()
        .map(|agent| RuleApplyTarget {
            scope: "agent",
            target_id: agent.id.clone(),
            kind: agent.kind.clone(),
            runtime: agent.runtime.clone(),
            project: None,
        })
        .collect()
}

fn toggles_for(state: &AppState, target: &RuleApplyTarget) -> std::collections::HashMap<String, AssetToggle> {
    match target.scope {
        "agent" => state
            .agents
            .iter()
            .find(|agent| agent.id == target.target_id)
            .map(|agent| agent.toggles.clone())
            .unwrap_or_default(),
        "project" => state
            .projects
            .iter()
            .find(|project| project.id == target.target_id)
            .and_then(|project| find_project_binding(project, &target.kind))
            .map(|binding| binding.toggles.clone())
            .unwrap_or_default(),
        _ => Default::default(),
    }
}

fn toggles_mut<'a>(
    state: &'a mut AppState,
    target: &RuleApplyTarget,
) -> Option<&'a mut std::collections::HashMap<String, AssetToggle>> {
    match target.scope {
        "agent" => state
            .agents
            .iter_mut()
            .find(|agent| agent.id == target.target_id)
            .map(|agent| &mut agent.toggles),
        "project" => {
            let kind = target.kind.clone();
            state
                .projects
                .iter_mut()
                .find(|project| project.id == target.target_id)
                .and_then(|project| find_project_binding_mut(project, &kind))
                .map(|binding| &mut binding.toggles)
        }
        _ => None,
    }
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
        if target.kind == AgentKind::Codex && target.project.is_none() {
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
        let result = apply::apply_rules_merge(
            repo,
            &target.kind,
            &target.runtime,
            target.project.as_deref(),
            &enabled,
        )?;
        if let Some(slot) = toggles_mut(state, &target) {
            for rule in &enabled {
                if let Some(toggle) = slot.get_mut(&rule.id) {
                    toggle.status = result.status.clone();
                    toggle.message = result.message.clone();
                }
            }
        }
    }
    Ok(())
}

