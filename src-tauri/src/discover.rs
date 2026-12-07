use crate::adapters::{adapter_for, agent_home, AgentAdapter, McpConfigFormat};
use crate::codex_mcp;
use crate::error::{AppError, AppResult};
use crate::models::{AgentKind, AssetKind, Runtime};
use crate::runtime::{self, LinkProbe};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ExternalAsset {
    pub name: String,
    pub kind: AssetKind,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// List skill/mcp/rule entries present on an agent that are NOT managed by Agent Sync.
pub fn list_external(kind: &AgentKind, runtime: &Runtime) -> AppResult<Vec<ExternalAsset>> {
    let adapter = adapter_for(kind);
    let home = agent_home(runtime)?;
    let mut out = Vec::new();

    out.extend(scan_skills(adapter.as_ref(), runtime, None, false)?);
    out.extend(scan_merged_rules_file(
        kind,
        adapter.as_ref(),
        runtime,
        &home,
    )?);
    // Also surface other user files sitting beside the merge target (Cursor rules dir, etc.).
    out.extend(scan_sibling_rule_files(
        kind,
        adapter.as_ref(),
        runtime,
        &home,
    )?);
    out.extend(scan_mcp(adapter.as_ref(), runtime, None, false)?);

    out.sort_by(|a, b| {
        a.kind
            .as_order()
            .cmp(&b.kind.as_order())
            .then(a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Unmanaged skills and MCP present in the project folder for this agent.
pub fn list_project_installed(
    kind: &AgentKind,
    runtime: &Runtime,
    project: &Path,
) -> AppResult<Vec<ExternalAsset>> {
    let adapter = adapter_for(kind);
    let mut out = Vec::new();
    out.extend(scan_skills(
        adapter.as_ref(),
        runtime,
        Some(project),
        false,
    )?);
    out.extend(scan_mcp(adapter.as_ref(), runtime, Some(project), false)?);
    for item in &mut out {
        item.detail = None;
    }
    out.sort_by(|a, b| {
        a.kind
            .as_order()
            .cmp(&b.kind.as_order())
            .then(a.name.cmp(&b.name))
    });
    Ok(out)
}

trait KindOrder {
    fn as_order(&self) -> u8;
}

impl KindOrder for AssetKind {
    fn as_order(&self) -> u8 {
        match self {
            AssetKind::Skill => 0,
            AssetKind::Mcp => 1,
            AssetKind::Rule => 2,
        }
    }
}

fn skills_dir(
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    project: Option<&Path>,
) -> AppResult<PathBuf> {
    let sample = adapter.skill_target(runtime, project, "__name__")?;
    sample
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| AppError::msg("Invalid skills directory"))
}

fn scan_skills(
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    project: Option<&Path>,
    include_managed: bool,
) -> AppResult<Vec<ExternalAsset>> {
    let dir = skills_dir(adapter, runtime, project)?;
    let mut out = Vec::new();
    for (name, _is_dir) in runtime::list_entries(&dir, runtime)? {
        if name.starts_with('.') {
            continue;
        }
        let path = dir.join(&name);
        if !include_managed && is_managed_skill(&path, runtime)? {
            continue;
        }
        let detail = match runtime::read_link_target(&path, runtime)? {
            Some(target) => format!("symlink → {target}"),
            None => "Installed on agent (read-only)".into(),
        };
        out.push(ExternalAsset {
            name,
            kind: AssetKind::Skill,
            path: path.display().to_string(),
            detail: Some(detail),
        });
    }
    Ok(out)
}

fn scan_merged_rules_file(
    kind: &AgentKind,
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    home: &Path,
) -> AppResult<Vec<ExternalAsset>> {
    if *kind == AgentKind::Codex {
        return Ok(vec![]);
    }
    let path = adapter.rule_target(home)?;
    let label = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "rules".into());
    match runtime::probe_link(&path, runtime)? {
        LinkProbe::Missing => Ok(vec![]),
        LinkProbe::ManagedSymlink => Ok(vec![ExternalAsset {
            name: label,
            kind: AssetKind::Rule,
            path: path.display().to_string(),
            detail: Some("User rules file (read-only)".into()),
        }]),
        LinkProbe::Other => {
            if let Some(raw) = runtime::read_text_file(&path, runtime)? {
                if crate::frontmatter::has_agent_sync_marker(&raw) {
                    return Ok(vec![]);
                }
            }
            Ok(vec![ExternalAsset {
                name: label,
                kind: AssetKind::Rule,
                path: path.display().to_string(),
                detail: Some("User-maintained rules file (read-only)".into()),
            }])
        }
    }
}

fn scan_sibling_rule_files(
    kind: &AgentKind,
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    home: &Path,
) -> AppResult<Vec<ExternalAsset>> {
    // Only Cursor keeps a rules directory with many sibling files besides AGENTS.mdc.
    if *kind != AgentKind::Cursor {
        return Ok(vec![]);
    }
    let merge = adapter.rule_target(home)?;
    let Some(dir) = merge.parent() else {
        return Ok(vec![]);
    };
    let merge_name = merge
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut out = Vec::new();
    for (name, _is_dir) in runtime::list_entries(dir, runtime)? {
        if name.starts_with('.') || name == merge_name {
            continue;
        }
        let path = dir.join(&name);
        out.push(ExternalAsset {
            name,
            kind: AssetKind::Rule,
            path: path.display().to_string(),
            detail: Some("Installed on agent (read-only)".into()),
        });
    }
    Ok(out)
}

fn scan_mcp(
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    project: Option<&Path>,
    include_managed: bool,
) -> AppResult<Vec<ExternalAsset>> {
    let cfg = adapter.mcp_config_path(runtime, project)?;
    match adapter.mcp_format() {
        McpConfigFormat::CodexToml => scan_mcp_codex_toml(&cfg, runtime, include_managed),
        McpConfigFormat::JsonMcpServers => scan_mcp_json(&cfg, runtime, include_managed),
    }
}

fn scan_mcp_codex_toml(
    cfg: &Path,
    runtime: &Runtime,
    include_managed: bool,
) -> AppResult<Vec<ExternalAsset>> {
    let mut out = Vec::new();
    for entry in codex_mcp::list_entries(cfg, runtime)? {
        if entry.managed && !include_managed {
            continue;
        }
        out.push(ExternalAsset {
            name: entry.name,
            kind: AssetKind::Mcp,
            path: cfg.display().to_string(),
            detail: Some(format!("{} · read-only", entry.detail)),
        });
    }
    Ok(out)
}

fn scan_mcp_json(
    cfg: &Path,
    runtime: &Runtime,
    include_managed: bool,
) -> AppResult<Vec<ExternalAsset>> {
    let Some(raw) = runtime::read_text_file(cfg, runtime)? else {
        return Ok(vec![]);
    };
    let value: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let Some(servers) = value.get("mcpServers").and_then(|v| v.as_object()) else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for (name, entry) in servers {
        let managed = entry
            .get("_agentSync")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if managed && !include_managed {
            continue;
        }
        let command = entry.get("command").and_then(|v| v.as_str()).unwrap_or("");
        let url = entry.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let detail = if !url.is_empty() {
            format!("url: {url} · read-only")
        } else if !command.is_empty() {
            format!("command: {command} · read-only")
        } else {
            "Installed on agent (read-only)".into()
        };
        out.push(ExternalAsset {
            name: name.clone(),
            kind: AssetKind::Mcp,
            path: cfg.display().to_string(),
            detail: Some(detail),
        });
    }
    Ok(out)
}

fn is_managed_skill(path: &Path, runtime: &Runtime) -> AppResult<bool> {
    match runtime::probe_link(path, runtime)? {
        LinkProbe::Missing | LinkProbe::ManagedSymlink => Ok(false),
        LinkProbe::Other => {
            let skill_md = path.join("SKILL.md");
            match runtime::read_text_file(&skill_md, runtime)? {
                Some(raw) => Ok(crate::frontmatter::has_agent_sync_marker(&raw)),
                None => Ok(false),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scan_mcp_skips_agent_sync_managed_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_dir = tmp.path().join("proj").join(".cursor");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("mcp.json"),
            r#"{
              "mcpServers": {
                "mine": { "command": "npx" },
                "synced": { "command": "echo", "_agentSync": true }
              }
            }"#,
        )
        .unwrap();

        let adapter = adapter_for(&AgentKind::Cursor);
        let items = scan_mcp(
            adapter.as_ref(),
            &Runtime::Native,
            Some(&tmp.path().join("proj")),
            false,
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "mine");
        assert_eq!(items[0].kind, AssetKind::Mcp);
    }

    #[test]
    fn scan_mcp_codex_toml_lists_unmanaged_only() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_dir = tmp.path().join("home").join(".codex");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("config.toml"),
            r#"
model = "gpt"

[mcp_servers.manual]
url = "https://example.com/manual"

# agent-sync: managed
[mcp_servers.synced]
url = "https://example.com/synced"
"#,
        )
        .unwrap();

        // Point native home via temporary HOME is hard; call scan helper on path via adapter
        // by using project-scoped Codex config under .codex/config.toml.
        let project = tmp.path().join("proj");
        fs::create_dir_all(project.join(".codex")).unwrap();
        fs::write(
            project.join(".codex").join("config.toml"),
            r#"
[mcp_servers.manual]
command = "uv"

# agent-sync: managed
[mcp_servers.synced]
url = "https://example.com/synced"
"#,
        )
        .unwrap();

        let adapter = adapter_for(&AgentKind::Codex);
        let items = scan_mcp(adapter.as_ref(), &Runtime::Native, Some(&project), false).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "manual");
        assert!(items[0]
            .detail
            .as_deref()
            .unwrap_or("")
            .contains("command: uv"));
    }

    #[test]
    fn scan_skills_lists_external_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("proj");
        let skills = project.join(".cursor").join("skills");
        fs::create_dir_all(skills.join("user-skill")).unwrap();
        fs::write(skills.join("user-skill").join("SKILL.md"), "# u").unwrap();

        let adapter = adapter_for(&AgentKind::Cursor);
        let items = scan_skills(adapter.as_ref(), &Runtime::Native, Some(&project), false).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "user-skill");
        assert_eq!(items[0].kind, AssetKind::Skill);
    }

    #[test]
    fn scan_merged_rules_skips_managed_shows_user() {
        let home = tempfile::tempdir().unwrap();
        let adapter = adapter_for(&AgentKind::Claude);
        let path = adapter.rule_target(home.path()).unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "---\nagentSync: true\n---\n\n# managed\n").unwrap();
        let empty = scan_merged_rules_file(
            &AgentKind::Claude,
            adapter.as_ref(),
            &Runtime::Native,
            home.path(),
        )
        .unwrap();
        assert!(empty.is_empty());

        fs::write(&path, "# user file\n").unwrap();
        let items = scan_merged_rules_file(
            &AgentKind::Claude,
            adapter.as_ref(),
            &Runtime::Native,
            home.path(),
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "CLAUDE.md");
    }

    #[test]
    fn scan_skills_skips_agent_sync_marked_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("proj");
        let skills = project.join(".cursor").join("skills");
        fs::create_dir_all(skills.join("synced")).unwrap();
        fs::write(
            skills.join("synced").join("SKILL.md"),
            "---\nname: synced\nagentSync: true\n---\n\n# s\n",
        )
        .unwrap();
        fs::create_dir_all(skills.join("manual")).unwrap();
        fs::write(skills.join("manual").join("SKILL.md"), "# m\n").unwrap();

        let adapter = adapter_for(&AgentKind::Cursor);
        let items = scan_skills(adapter.as_ref(), &Runtime::Native, Some(&project), false).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "manual");
    }

    #[test]
    fn list_project_installed_lists_only_unmanaged() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("www");
        let skills = project.join(".codex").join("skills");
        fs::create_dir_all(skills.join("b2b")).unwrap();
        fs::write(skills.join("b2b").join("SKILL.md"), "# b2b\n").unwrap();
        fs::create_dir_all(skills.join("synced")).unwrap();
        fs::write(
            skills.join("synced").join("SKILL.md"),
            "---\nagentSync: true\n---\n\n# s\n",
        )
        .unwrap();
        fs::write(
            project.join(".codex").join("config.toml"),
            "# agent-sync: managed\n[mcp_servers.managed_mcp]\nurl = \"https://example.com/managed\"\n\n[mcp_servers.b2b_mysql_mcp_server]\nurl = \"https://example.com/mcp\"\n",
        )
        .unwrap();

        let items = list_project_installed(&AgentKind::Codex, &Runtime::Native, &project).unwrap();
        let names: Vec<_> = items.iter().map(|item| item.name.as_str()).collect();
        assert!(names.contains(&"b2b"));
        assert!(names.contains(&"b2b_mysql_mcp_server"));
        assert!(!names.contains(&"synced"));
        assert!(!names.contains(&"managed_mcp"));
    }

    #[test]
    fn wsl_codex_lists_external_symlink_skills() {
        if !cfg!(windows) || !crate::runtime::wsl_available() {
            return;
        }
        let Some(distro) = crate::runtime::list_wsl_distros()
            .ok()
            .and_then(|d| d.into_iter().find(|n| n.contains("Ubuntu")))
        else {
            return;
        };
        let items = list_external(&AgentKind::Codex, &Runtime::Wsl { distro }).unwrap();
        assert!(
            items.iter().any(|a| {
                a.kind == AssetKind::Skill && (a.name == "coding" || a.name == "xlsx")
            }),
            "expected WSL Codex external skills, got: {items:?}"
        );
        assert!(
            items.iter().any(|a| {
                a.name == "coding" && a.detail.as_deref().is_some_and(|d| d.contains("symlink →"))
            }),
            "coding skill should show symlink target, got: {items:?}"
        );
    }
}
