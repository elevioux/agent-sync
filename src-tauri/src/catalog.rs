//! Library identity lives in `~/.agent-sync/catalog.json`.
//! Files are stored by id. Display names are a separate field.

use crate::error::{AppError, AppResult};
use crate::models::{AgentTarget, AppState, AssetKind, McpManifest, ProjectTarget};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const CATALOG_FILE: &str = "catalog.json";
const PENDING_FILE: &str = "catalog.pending.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub kind: AssetKind,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Catalog {
    pub assets: Vec<CatalogEntry>,
    /// Old `kind:name` ids from the one-time move onto stable ids.
    /// Cleared after state.json has been rewritten.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub legacy_ids: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingMove {
    legacy_id: String,
    id: String,
    kind: AssetKind,
    name: String,
    from: String,
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Pending {
    moves: Vec<PendingMove>,
}

pub fn load(repo: &Path) -> AppResult<Catalog> {
    let path = repo.join(CATALOG_FILE);
    if !path.is_file() {
        return Err(AppError::msg("Library catalog is missing"));
    }
    let raw = fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&raw)?)
}

/// Read the catalog, finishing a library move onto stable ids when needed.
/// The returned map is old id → new id, empty once state.json has caught up.
pub fn ensure(repo: &Path) -> AppResult<(Catalog, HashMap<String, String>)> {
    if !repo.is_dir() {
        return Err(AppError::msg(format!(
            "Unified repo not found: {}",
            repo.display()
        )));
    }
    if repo.join(CATALOG_FILE).is_file() {
        let _ = fs::remove_file(repo.join(PENDING_FILE));
        let catalog = load(repo)?;
        return Ok((catalog.clone(), catalog.legacy_ids));
    }
    if !repo.join(PENDING_FILE).is_file() {
        let pending = plan_legacy(repo)?;
        write_json(&repo.join(PENDING_FILE), &pending)?;
    }
    finish_pending(repo)
}

pub fn clear_legacy_ids(repo: &Path) -> AppResult<()> {
    let mut catalog = load(repo)?;
    if catalog.legacy_ids.is_empty() {
        return Ok(());
    }
    catalog.legacy_ids.clear();
    write_json(&repo.join(CATALOG_FILE), &catalog)
}

pub fn insert(repo: &Path, entry: CatalogEntry) -> AppResult<()> {
    let (mut catalog, _) = ensure(repo)?;
    if catalog.assets.iter().any(|asset| {
        asset.id == entry.id || (asset.kind == entry.kind && asset.name == entry.name)
    }) {
        return Err(AppError::msg(exists_message(entry.kind, &entry.name)));
    }
    catalog.assets.push(entry);
    write_json(&repo.join(CATALOG_FILE), &catalog)
}

pub fn set_name(repo: &Path, id: &str, name: &str) -> AppResult<()> {
    let mut catalog = load(repo)?;
    let kind = catalog
        .assets
        .iter()
        .find(|asset| asset.id == id)
        .map(|asset| asset.kind.clone())
        .ok_or_else(|| AppError::msg("Asset not found in library"))?;
    if catalog
        .assets
        .iter()
        .any(|asset| asset.kind == kind && asset.name == name && asset.id != id)
    {
        return Err(AppError::msg(exists_message(kind, name)));
    }
    let entry = catalog
        .assets
        .iter_mut()
        .find(|asset| asset.id == id)
        .ok_or_else(|| AppError::msg("Asset not found in library"))?;
    entry.name = name.to_string();
    write_json(&repo.join(CATALOG_FILE), &catalog)
}

pub fn remove(repo: &Path, id: &str) -> AppResult<()> {
    let mut catalog = load(repo)?;
    let before = catalog.assets.len();
    catalog.assets.retain(|asset| asset.id != id);
    if catalog.assets.len() == before {
        return Err(AppError::msg("Asset not found in library"));
    }
    write_json(&repo.join(CATALOG_FILE), &catalog)
}

pub fn exists_message(kind: AssetKind, name: &str) -> String {
    let label = match kind {
        AssetKind::Skill => "Skill",
        AssetKind::Rule => "Rule",
        AssetKind::Mcp => "MCP",
    };
    format!("{label} '{name}' already exists in the library. Remove it or choose Replace.")
}

pub fn remap_state_ids(state: &mut AppState, legacy: &HashMap<String, String>) {
    if legacy.is_empty() {
        return;
    }
    for agent in &mut state.agents {
        remap_agent(agent, legacy);
    }
    for project in &mut state.projects {
        remap_project(project, legacy);
    }
    state.library_enabled = remap_map(std::mem::take(&mut state.library_enabled), legacy);
    state.rule_order = state
        .rule_order
        .iter()
        .map(|id| legacy.get(id).cloned().unwrap_or_else(|| id.clone()))
        .collect();
}

fn remap_agent(agent: &mut AgentTarget, legacy: &HashMap<String, String>) {
    agent.toggles = remap_map(std::mem::take(&mut agent.toggles), legacy);
}

fn remap_project(project: &mut ProjectTarget, legacy: &HashMap<String, String>) {
    for binding in &mut project.agents {
        binding.toggles = remap_map(std::mem::take(&mut binding.toggles), legacy);
    }
}

fn remap_map<T>(map: HashMap<String, T>, legacy: &HashMap<String, String>) -> HashMap<String, T> {
    map.into_iter()
        .map(|(key, value)| {
            (
                legacy.get(&key).cloned().unwrap_or(key),
                value,
            )
        })
        .collect()
}

fn finish_pending(repo: &Path) -> AppResult<(Catalog, HashMap<String, String>)> {
    let pending_path = repo.join(PENDING_FILE);
    let raw = fs::read_to_string(&pending_path)?;
    let pending: Pending = serde_json::from_str(&raw)?;
    for item in &pending.moves {
        let from = repo.join(rel_to_path(&item.from));
        let to = repo.join(rel_to_path(&item.path));
        if from.exists() {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            if to.exists() {
                return Err(AppError::msg(format!(
                    "Cannot move {} onto existing {}",
                    item.from, item.path
                )));
            }
            fs::rename(&from, &to)?;
        } else if !to.exists() {
            return Err(AppError::msg(format!(
                "Library file missing during catalog move: {}",
                item.from
            )));
        }
    }
    let mut legacy_ids = HashMap::new();
    let mut assets = Vec::new();
    for item in &pending.moves {
        legacy_ids.insert(item.legacy_id.clone(), item.id.clone());
        assets.push(CatalogEntry {
            id: item.id.clone(),
            kind: item.kind.clone(),
            name: item.name.clone(),
            path: item.path.clone(),
        });
    }
    let catalog = Catalog { assets, legacy_ids };
    write_json(&repo.join(CATALOG_FILE), &catalog)?;
    let _ = fs::remove_file(&pending_path);
    let map = catalog.legacy_ids.clone();
    Ok((catalog, map))
}

fn plan_legacy(repo: &Path) -> AppResult<Pending> {
    let mut moves = Vec::new();
    plan_skills(repo, &mut moves)?;
    plan_rules(repo, &mut moves)?;
    plan_mcp(repo, &mut moves)?;
    let mut seen = HashMap::new();
    for item in &moves {
        if seen.insert(item.legacy_id.clone(), ()).is_some() {
            return Err(AppError::msg(format!(
                "Duplicate library id '{}'",
                item.legacy_id
            )));
        }
    }
    Ok(Pending { moves })
}

fn plan_skills(repo: &Path, moves: &mut Vec<PendingMove>) -> AppResult<()> {
    let dir = repo.join("skills");
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let id = Uuid::new_v4().to_string();
        moves.push(PendingMove {
            legacy_id: format!("skill:{name}"),
            id: id.clone(),
            kind: AssetKind::Skill,
            name,
            from: format!("skills/{}", entry.file_name().to_string_lossy()),
            path: format!("skills/{id}"),
        });
    }
    Ok(())
}

fn plan_rules(repo: &Path, moves: &mut Vec<PendingMove>) -> AppResult<()> {
    let dir = repo.join("rules");
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let ft = entry.file_type()?;
        if ft.is_file() && (name.ends_with(".md") || name.ends_with(".mdc")) {
            let stem = Path::new(&name)
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| name.clone());
            let id = Uuid::new_v4().to_string();
            let ext = Path::new(&name)
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("md");
            moves.push(PendingMove {
                legacy_id: format!("rule:{stem}"),
                id: id.clone(),
                kind: AssetKind::Rule,
                name: stem,
                from: format!("rules/{name}"),
                path: format!("rules/{id}.{ext}"),
            });
        } else if ft.is_dir() {
            let id = Uuid::new_v4().to_string();
            moves.push(PendingMove {
                legacy_id: format!("rule:{name}"),
                id: id.clone(),
                kind: AssetKind::Rule,
                name: name.clone(),
                from: format!("rules/{name}"),
                path: format!("rules/{id}"),
            });
        }
    }
    Ok(())
}

fn plan_mcp(repo: &Path, moves: &mut Vec<PendingMove>) -> AppResult<()> {
    let dir = repo.join("mcp");
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let raw = fs::read_to_string(&path)?;
        let manifest: McpManifest = serde_json::from_str(&raw)?;
        let name = if manifest.name.trim().is_empty() {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "mcp".into())
        } else {
            manifest.name.clone()
        };
        let id = Uuid::new_v4().to_string();
        moves.push(PendingMove {
            legacy_id: format!("mcp:{name}"),
            id: id.clone(),
            kind: AssetKind::Mcp,
            name,
            from: format!("mcp/{file_name}"),
            path: format!("mcp/{id}.json"),
        });
    }
    Ok(())
}

fn rel_to_path(value: &str) -> PathBuf {
    PathBuf::from(value.replace('/', std::path::MAIN_SEPARATOR_STR))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_string_pretty(value)?;
    fs::write(path, raw)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApplyStatus, AssetToggle};
    use std::fs;

    #[test]
    fn legacy_files_gain_stable_ids_and_toggles_follow() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        fs::create_dir_all(repo.join("skills/hello-skill")).unwrap();
        fs::write(repo.join("skills/hello-skill/SKILL.md"), "# hi").unwrap();
        fs::create_dir_all(repo.join("rules")).unwrap();
        fs::write(repo.join("rules/agents-core.md"), "# rules").unwrap();
        fs::create_dir_all(repo.join("mcp")).unwrap();
        fs::write(
            repo.join("mcp/demo.json"),
            r#"{"name":"demo","command":"npx"}"#,
        )
        .unwrap();

        let (catalog, legacy) = ensure(repo).unwrap();
        assert_eq!(catalog.assets.len(), 3);
        assert!(legacy.contains_key("skill:hello-skill"));
        assert!(legacy.contains_key("rule:agents-core"));
        assert!(legacy.contains_key("mcp:demo"));
        assert!(!repo.join("skills/hello-skill").exists());
        assert!(!repo.join("mcp/demo.json").exists());
        let skill = catalog
            .assets
            .iter()
            .find(|asset| asset.name == "hello-skill")
            .unwrap();
        assert!(repo.join(&skill.path).join("SKILL.md").is_file());

        let mut state = AppState::default();
        state.agents.push(AgentTarget {
            id: "agent-1".into(),
            kind: crate::models::AgentKind::Cursor,
            runtime: crate::models::Runtime::Native,
            toggles: HashMap::from([(
                "skill:hello-skill".into(),
                AssetToggle {
                    enabled: true,
                    status: ApplyStatus::On,
                    message: None,
                },
            )]),
        });
        state.library_enabled.insert("mcp:demo".into(), false);
        state.rule_order.push("rule:agents-core".into());
        remap_state_ids(&mut state, &legacy);
        let new_skill = legacy.get("skill:hello-skill").unwrap();
        assert!(state.agents[0].toggles.contains_key(new_skill));
        assert!(!state.agents[0].toggles.contains_key("skill:hello-skill"));
        assert_eq!(
            state.library_enabled.get(legacy.get("mcp:demo").unwrap()),
            Some(&false)
        );
        assert_eq!(
            state.rule_order,
            vec![legacy.get("rule:agents-core").unwrap().clone()]
        );

        clear_legacy_ids(repo).unwrap();
        let (again, map) = ensure(repo).unwrap();
        assert!(map.is_empty());
        assert_eq!(
            again
                .assets
                .iter()
                .find(|asset| asset.name == "hello-skill")
                .unwrap()
                .id,
            skill.id
        );
    }
}
