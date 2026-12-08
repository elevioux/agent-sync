use crate::adapters::{adapter_for, agent_home, AgentAdapter, McpConfigFormat};
use crate::codex_mcp;
use crate::error::{AppError, AppResult};
use crate::frontmatter::{ensure_agent_sync_marker, has_agent_sync_marker};
use crate::models::{
    status_code, AgentKind, ApplyStatus, AssetInfo, AssetKind, AssetToggle, McpManifest,
    RuleFileView, Runtime,
};
use crate::runtime::{self, LinkProbe};
use crate::scan::{asset_source_path, load_mcp_manifest};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

pub fn apply_asset(
    repo: &Path,
    asset: &AssetInfo,
    agent: &AgentKind,
    runtime: &Runtime,
    project: Option<&Path>,
    enable: bool,
) -> AssetToggle {
    match try_apply(repo, asset, agent, runtime, project, enable) {
        Ok(toggle) => toggle,
        Err(err) => AssetToggle {
            enabled: enable,
            status: ApplyStatus::Error,
            message: Some(err.to_string()),
            code: None,
        },
    }
}

fn try_apply(
    repo: &Path,
    asset: &AssetInfo,
    agent: &AgentKind,
    runtime: &Runtime,
    project: Option<&Path>,
    enable: bool,
) -> AppResult<AssetToggle> {
    let adapter = adapter_for(agent);
    match asset.kind {
        AssetKind::Skill => {
            apply_skill_copy(repo, asset, adapter.as_ref(), runtime, project, enable)
        }
        AssetKind::Rule => {
            if project.is_some() {
                return Err(AppError::msg("Rules only apply to agents, not projects."));
            }
            if *agent == AgentKind::Codex {
                return Ok(AssetToggle {
                    enabled: enable,
                    status: ApplyStatus::Skipped,
                    message: Some("Codex has no global rules file.".into()),
                    code: Some(status_code::CODEX_NO_RULES_FILE.into()),
                });
            }
            let enabled = if enable { vec![asset.clone()] } else { vec![] };
            let home = if *agent == AgentKind::Cursor {
                None
            } else {
                Some(agent_home(runtime)?)
            };
            apply_rules_merge(repo, agent, runtime, home.as_deref(), &enabled)
        }
        AssetKind::Mcp => apply_mcp(repo, asset, adapter.as_ref(), runtime, project, enable),
    }
}

/// Rebuild the agent-global merged rules file from enabled rules (UI order preserved).
///
/// - Claude: `.claude/CLAUDE.md`
/// - Pi: `.pi/agent/AGENTS.md`
/// - Cursor and Codex: no rules file. Cursor rules are copied into User Rules.
pub fn apply_rules_merge(
    repo: &Path,
    agent: &AgentKind,
    runtime: &Runtime,
    home: Option<&Path>,
    enabled_rules: &[AssetInfo],
) -> AppResult<AssetToggle> {
    if *agent == AgentKind::Codex {
        return Ok(AssetToggle {
            enabled: !enabled_rules.is_empty(),
            status: ApplyStatus::Skipped,
            message: Some("Codex has no global rules file.".into()),
            code: Some(status_code::CODEX_NO_RULES_FILE.into()),
        });
    }
    // The editor does not load ~/.cursor/rules/AGENTS.mdc. Do not write it.
    if *agent == AgentKind::Cursor {
        return Ok(AssetToggle {
            enabled: !enabled_rules.is_empty(),
            status: if enabled_rules.is_empty() {
                ApplyStatus::Off
            } else {
                ApplyStatus::On
            },
            message: None,
            code: None,
        });
    }

    let home = home.ok_or_else(|| AppError::msg("Agent home is required for global rules."))?;
    let adapter = adapter_for(agent);
    let target = adapter.rule_target(home)?;
    let rel_label = match agent {
        AgentKind::Cursor => ".cursor/rules/AGENTS.mdc",
        AgentKind::Claude => ".claude/CLAUDE.md",
        AgentKind::Codex => "rules file",
        AgentKind::Pi => ".pi/agent/AGENTS.md",
    };

    match merged_file_state(&target, runtime)? {
        MergedFileState::UserOwned => {
            return Ok(AssetToggle {
                enabled: !enabled_rules.is_empty(),
                status: ApplyStatus::Skipped,
                message: Some(format!(
                    "{rel_label} exists without Agent Sync meta; left untouched (read-only)."
                )),
                code: Some(status_code::RULES_FILE_USER_OWNED.into()),
            });
        }
        MergedFileState::Missing | MergedFileState::Managed => {}
    }

    if enabled_rules.is_empty() {
        if matches!(
            merged_file_state(&target, runtime)?,
            MergedFileState::Managed
        ) {
            runtime::remove_path(&target, runtime)?;
        }
        return Ok(AssetToggle {
            enabled: false,
            status: ApplyStatus::Off,
            message: None,
            code: None,
        });
    }

    let mut sections = Vec::new();
    for rule in enabled_rules {
        sections.push(read_rule_body(repo, rule)?);
    }
    let body = sections
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");

    let header = match agent {
        AgentKind::Cursor => {
            "---\nagentSync: true\nalwaysApply: true\ndescription: Merged by Agent Sync from enabled rules\n---\n\n"
        }
        AgentKind::Claude | AgentKind::Codex | AgentKind::Pi => {
            "---\nagentSync: true\ndescription: Merged by Agent Sync from enabled rules\n---\n\n"
        }
    };

    let mut content = String::from(header);
    content.push_str(&body);
    if !body.is_empty() && !body.ends_with('\n') {
        content.push('\n');
    }
    debug_assert!(has_agent_sync_marker(&content));

    runtime::write_text_file(&target, &content, runtime)?;
    let (message, code) = cross_fs_status(repo, runtime);
    Ok(AssetToggle {
        enabled: true,
        status: ApplyStatus::On,
        message,
        code,
    })
}

/// `order` is the library drag order. Rules missing from it stay in name order after the rest.
pub fn sort_rules(rules: &mut [AssetInfo], order: &[String]) {
    rules.sort_by(|a, b| rule_order_key(a, order).cmp(&rule_order_key(b, order)));
}

fn rule_order_key<'a>(asset: &'a AssetInfo, order: &[String]) -> (usize, &'a str) {
    match order.iter().position(|id| id == &asset.id) {
        Some(index) => (index, ""),
        None => (usize::MAX, asset.name.as_str()),
    }
}

/// Keep known rule ids, drop duplicates and unknown ids, then append the rest by name.
pub fn normalize_rule_order(rules: &[AssetInfo], requested: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for id in requested {
        let id = id.trim();
        if id.is_empty() || out.iter().any(|existing| existing == id) {
            continue;
        }
        if rules
            .iter()
            .any(|rule| rule.kind == AssetKind::Rule && rule.id == id)
        {
            out.push(id.to_string());
        }
    }
    let mut rest: Vec<&AssetInfo> = rules
        .iter()
        .filter(|rule| rule.kind == AssetKind::Rule && !out.iter().any(|id| id == &rule.id))
        .collect();
    rest.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(rest.into_iter().map(|rule| rule.id.clone()));
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MergedFileState {
    Missing,
    Managed,
    UserOwned,
}

fn merged_file_state(path: &Path, runtime: &Runtime) -> AppResult<MergedFileState> {
    match runtime::probe_link(path, runtime)? {
        LinkProbe::Missing => Ok(MergedFileState::Missing),
        LinkProbe::ManagedSymlink => Ok(MergedFileState::UserOwned),
        LinkProbe::Other => match runtime::read_text_file(path, runtime)? {
            Some(raw) if has_agent_sync_marker(&raw) => Ok(MergedFileState::Managed),
            Some(_) => Ok(MergedFileState::UserOwned),
            None => Ok(MergedFileState::Missing),
        },
    }
}

fn read_rule_body(repo: &Path, asset: &AssetInfo) -> AppResult<String> {
    let source = asset_source_path(repo, &asset.relative_path);
    if source.is_file() {
        return Ok(fs::read_to_string(&source)?);
    }
    if source.is_dir() {
        let mut parts = Vec::new();
        let mut entries: Vec<_> = fs::read_dir(&source)?.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_file()
                && (name.ends_with(".md")
                    || name.ends_with(".mdc")
                    || name.eq_ignore_ascii_case("AGENTS.md"))
            {
                parts.push(fs::read_to_string(path)?);
            }
        }
        if parts.is_empty() {
            return Err(AppError::msg(format!(
                "Rule directory has no markdown: {}",
                source.display()
            )));
        }
        return Ok(parts.join("\n\n"));
    }
    Err(AppError::msg(format!(
        "Rule source missing: {}",
        source.display()
    )))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SkillTargetState {
    Missing,
    Managed,
    Other,
}

fn skill_target_state(target: &Path, runtime: &Runtime) -> AppResult<SkillTargetState> {
    match runtime::probe_link(target, runtime)? {
        LinkProbe::Missing => Ok(SkillTargetState::Missing),
        // Symlinks (including old installs) are not managed — only agentSync copies are.
        LinkProbe::ManagedSymlink => Ok(SkillTargetState::Other),
        LinkProbe::Other => {
            let skill_md = target.join("SKILL.md");
            match runtime::read_text_file(&skill_md, runtime)? {
                Some(raw) if has_agent_sync_marker(&raw) => Ok(SkillTargetState::Managed),
                _ => Ok(SkillTargetState::Other),
            }
        }
    }
}

fn apply_skill_copy(
    repo: &Path,
    asset: &AssetInfo,
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    project: Option<&Path>,
    enable: bool,
) -> AppResult<AssetToggle> {
    let source = asset_source_path(repo, &asset.relative_path);
    if !source.exists() {
        return Err(AppError::msg(format!(
            "Source missing: {}",
            source.display()
        )));
    }
    let target = adapter.skill_target(runtime, project, &asset.name)?;

    if !enable {
        match skill_target_state(&target, runtime)? {
            SkillTargetState::Managed => {
                runtime::remove_path(&target, runtime)?;
            }
            SkillTargetState::Missing => {}
            SkillTargetState::Other => {
                return Ok(AssetToggle {
                    enabled: false,
                    status: ApplyStatus::Skipped,
                    message: Some(
                        "Target exists and is not Agent Sync–managed; left untouched.".into(),
                    ),
                    code: Some(status_code::SKILL_TARGET_UNMANAGED.into()),
                });
            }
        }
        return Ok(AssetToggle {
            enabled: false,
            status: ApplyStatus::Off,
            message: None,
            code: None,
        });
    }

    match skill_target_state(&target, runtime)? {
        SkillTargetState::Other => {
            return Ok(AssetToggle {
                enabled: true,
                status: ApplyStatus::Skipped,
                message: Some(
                    "Target already exists without Agent Sync marker; skipped. Resolve manually then retry."
                        .into(),
                ),
                code: Some(status_code::SKILL_TARGET_UNMANAGED.into()),
            });
        }
        SkillTargetState::Managed => {
            runtime::remove_path(&target, runtime)?;
        }
        SkillTargetState::Missing => {}
    }

    runtime::copy_dir(&source, &target, runtime)?;
    stamp_skill_marker(&target, runtime)?;

    let (message, code) = cross_fs_status(repo, runtime);
    Ok(AssetToggle {
        enabled: true,
        status: ApplyStatus::On,
        message,
        code,
    })
}

fn stamp_skill_marker(target: &Path, runtime: &Runtime) -> AppResult<()> {
    let skill_md = target.join("SKILL.md");
    let raw = runtime::read_text_file(&skill_md, runtime)?.unwrap_or_default();
    let stamped = ensure_agent_sync_marker(&raw);
    runtime::write_text_file(&skill_md, &stamped, runtime)
}

fn cross_fs_status(repo: &Path, runtime: &Runtime) -> (Option<String>, Option<String>) {
    match cross_fs_hint(repo, runtime) {
        Some(message) => (Some(message), Some(status_code::WSL_MNT_SLOW.into())),
        None => (None, None),
    }
}

fn cross_fs_hint(repo: &Path, runtime: &Runtime) -> Option<String> {
    if matches!(runtime, Runtime::Wsl { .. }) {
        if let Ok(p) = crate::path_util::windows_to_wsl(repo) {
            if p.starts_with("/mnt/") {
                return Some(
                    "WSL target uses files under /mnt (Windows drive); expect slower I/O. Re-toggle after library updates."
                        .into(),
                );
            }
        }
    }
    None
}

fn apply_mcp(
    repo: &Path,
    asset: &AssetInfo,
    adapter: &dyn AgentAdapter,
    runtime: &Runtime,
    project: Option<&Path>,
    enable: bool,
) -> AppResult<AssetToggle> {
    let mut manifest = load_mcp_manifest(repo, &asset.relative_path)?;
    manifest.name = asset.name.clone();
    if enable && adapter.kind() == AgentKind::Pi && manifest.transport_kind() == "sse" {
        return Err(crate::error::AppError::msg(
            "Pi MCP does not support SSE. Use http.",
        ));
    }
    let config_path = adapter.mcp_config_path(runtime, project)?;
    let format = adapter.mcp_format();

    if !enable {
        match format {
            McpConfigFormat::CodexToml => {
                codex_mcp::remove_entry(&config_path, runtime, &manifest.name)?;
            }
            McpConfigFormat::JsonMcpServers => {
                remove_mcp_entry(&config_path, runtime, &manifest.name)?;
            }
        }
        return Ok(AssetToggle {
            enabled: false,
            status: ApplyStatus::Off,
            message: None,
            code: None,
        });
    }

    let wrote = match format {
        McpConfigFormat::CodexToml => codex_mcp::upsert_entry(&config_path, runtime, &manifest),
        McpConfigFormat::JsonMcpServers => upsert_mcp_entry(&config_path, runtime, &manifest),
    };
    let dropped = match wrote {
        Ok(dropped) => dropped,
        Err(err) => {
            let message = err.to_string();
            if message.contains("left untouched") {
                return Ok(AssetToggle {
                    enabled: false,
                    status: ApplyStatus::Skipped,
                    message: Some(message),
                    code: Some(status_code::MCP_TARGET_UNMANAGED.into()),
                });
            }
            return Err(err);
        }
    };

    if let Some(message) = mcp_auth_followup(&manifest) {
        return Ok(AssetToggle {
            enabled: true,
            status: ApplyStatus::Error,
            message: Some(message),
            code: Some(status_code::MCP_AUTH_FOLLOWUP.into()),
        });
    }

    if !dropped.is_empty() {
        let mut keys = dropped.clone();
        keys.sort();
        return Ok(AssetToggle {
            enabled: true,
            status: ApplyStatus::On,
            message: Some(format!(
                "MCP '{}' keys not carried over to this target: {}",
                manifest.name,
                keys.join(", ")
            )),
            code: Some(status_code::MCP_FIELDS_DROPPED.into()),
        });
    }

    let (message, code) = cross_fs_status(repo, runtime);
    Ok(AssetToggle {
        enabled: true,
        status: ApplyStatus::On,
        message,
        code,
    })
}

fn mcp_has_authorization_header(manifest: &McpManifest) -> bool {
    manifest
        .headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("authorization") && !v.trim().is_empty())
}

/// Auth types that still need agent-side follow-up after config write.
fn mcp_auth_followup(manifest: &McpManifest) -> Option<String> {
    let auth = manifest.auth_type.as_deref().unwrap_or("").trim();
    if !auth.eq_ignore_ascii_case("bearer") || mcp_has_authorization_header(manifest) {
        return None;
    }
    Some(format!(
        "MCP '{}' needs an Authorization Bearer token in its library entry.",
        manifest.name
    ))
}

fn read_json_object(path: &Path, runtime: &Runtime) -> AppResult<Map<String, Value>> {
    match runtime::read_text_file(path, runtime)? {
        None => Ok(Map::new()),
        Some(raw) => {
            let value: Value = serde_json::from_str(&raw).unwrap_or(json!({}));
            Ok(value.as_object().cloned().unwrap_or_default())
        }
    }
}

fn upsert_mcp_entry(path: &Path, runtime: &Runtime, manifest: &McpManifest) -> AppResult<Vec<String>> {
    let mut root = read_json_object(path, runtime)?;
    let servers = root
        .entry("mcpServers".to_string())
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| AppError::msg("mcpServers must be an object"))?;

    if let Some(existing) = servers.get(&manifest.name) {
        let managed = existing
            .get("_agentSync")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !managed {
            return Err(AppError::msg(
                "MCP entry exists without Agent Sync marker; left untouched.",
            ));
        }
    }

    let mut entry = Map::new();
    // Keys imported from a JSON agent config (`envFile`, `auth`, `description` …).
    let mut dropped = Vec::new();
    if manifest.extra_format.as_deref() == Some(crate::mcp_fields::FORMAT_JSON) {
        for (key, value) in &manifest.extra {
            entry.insert(key.clone(), value.clone());
        }
    } else {
        dropped.extend(manifest.extra.keys().cloned());
    }
    if manifest.is_remote() {
        let url = manifest
            .url
            .as_ref()
            .map(|u| u.trim())
            .filter(|u| !u.is_empty())
            .ok_or_else(|| AppError::msg("MCP url is required for remote transport"))?;
        let transport = manifest.transport_kind();
        entry.insert("type".into(), json!(transport));
        entry.insert("url".into(), json!(url));
        if !manifest.headers.is_empty() {
            entry.insert("headers".into(), json!(manifest.headers));
        }
    } else {
        if let Some(cmd) = &manifest.command {
            entry.insert("command".into(), json!(cmd));
        }
        if !manifest.args.is_empty() {
            entry.insert("args".into(), json!(manifest.args));
        }
        if !manifest.env.is_empty() {
            entry.insert("env".into(), json!(manifest.env));
        }
    }
    entry.insert("_agentSync".into(), json!(true));
    servers.insert(manifest.name.clone(), Value::Object(entry));

    let pretty = serde_json::to_string_pretty(&Value::Object(root))?;
    runtime::write_text_file(path, &pretty, runtime)?;
    Ok(dropped)
}

pub fn mcp_key_blocked(
    kind: &AgentKind,
    runtime: &Runtime,
    project: Option<&Path>,
    name: &str,
) -> AppResult<()> {
    let adapter = adapter_for(kind);
    let path = adapter.mcp_config_path(runtime, project)?;
    match adapter.mcp_format() {
        McpConfigFormat::JsonMcpServers => json_mcp_key_blocked(&path, runtime, name),
        McpConfigFormat::CodexToml => crate::codex_mcp::key_blocked(&path, runtime, name),
    }
}

pub fn drop_managed_mcp(
    kind: &AgentKind,
    runtime: &Runtime,
    project: Option<&Path>,
    name: &str,
) -> AppResult<()> {
    let adapter = adapter_for(kind);
    let path = adapter.mcp_config_path(runtime, project)?;
    match adapter.mcp_format() {
        McpConfigFormat::JsonMcpServers => drop_managed_json_mcp(&path, runtime, name),
        McpConfigFormat::CodexToml => crate::codex_mcp::drop_managed(&path, runtime, name),
    }
}

fn json_mcp_key_blocked(path: &Path, runtime: &Runtime, name: &str) -> AppResult<()> {
    let root = read_json_object(path, runtime)?;
    if let Some(existing) = root
        .get("mcpServers")
        .and_then(|value| value.as_object())
        .and_then(|servers| servers.get(name))
    {
        let managed = existing
            .get("_agentSync")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        if !managed {
            return Err(AppError::msg(
                "MCP entry exists without Agent Sync marker; left untouched.",
            ));
        }
    }
    Ok(())
}

fn drop_managed_json_mcp(path: &Path, runtime: &Runtime, name: &str) -> AppResult<()> {
    let mut root = read_json_object(path, runtime)?;
    let Some(servers) = root
        .get_mut("mcpServers")
        .and_then(|value| value.as_object_mut())
    else {
        return Ok(());
    };
    let Some(entry) = servers.get(name) else {
        return Ok(());
    };
    let managed = entry
        .get("_agentSync")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if !managed {
        return Ok(());
    }
    servers.remove(name);
    let pretty = serde_json::to_string_pretty(&Value::Object(root))?;
    runtime::write_text_file(path, &pretty, runtime)
}

fn remove_mcp_entry(path: &Path, runtime: &Runtime, name: &str) -> AppResult<()> {
    let mut root = read_json_object(path, runtime)?;
    if let Some(servers) = root.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
        if let Some(entry) = servers.get(name) {
            let managed = entry
                .get("_agentSync")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if managed {
                servers.remove(name);
            } else {
                return Err(AppError::msg(
                    "MCP entry exists without Agent Sync marker; skipped removal.",
                ));
            }
        }
    }
    let pretty = serde_json::to_string_pretty(&Value::Object(root))?;
    runtime::write_text_file(path, &pretty, runtime)
}

/// Read the agent-global merged rules file. `content` is absent when the file is not there.
pub fn read_merged_rule(
    agent: &AgentKind,
    runtime: &Runtime,
    home: &Path,
) -> AppResult<RuleFileView> {
    let path = adapter_for(agent).rule_target(home)?;
    let content = runtime::read_text_file(&path, runtime)?;
    Ok(RuleFileView {
        path: path.display().to_string(),
        content,
    })
}

pub fn project_name_from_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApplyStatus, AssetInfo, AssetKind, Runtime};
    use std::fs;

    fn fixture_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("skills/hello-skill")).unwrap();
        fs::write(root.join("skills/hello-skill/SKILL.md"), "# skill").unwrap();
        fs::create_dir_all(root.join("rules")).unwrap();
        fs::write(root.join("rules/agents-core.md"), "# rule").unwrap();
        fs::create_dir_all(root.join("mcp")).unwrap();
        fs::write(
            root.join("mcp/demo.json"),
            r#"{
              "name": "demo",
              "command": "echo",
              "args": ["ok"],
              "auth_type": "none"
            }"#,
        )
        .unwrap();
        fs::write(
            root.join("mcp/needs-auth.json"),
            r#"{
              "name": "needs-auth",
              "command": "echo",
              "args": ["auth"],
              "auth_type": "oauth",
              "auth_hint": "Sign in required"
            }"#,
        )
        .unwrap();
        dir
    }

    fn skill_asset() -> AssetInfo {
        AssetInfo {
            id: "skill:hello-skill".into(),
            name: "hello-skill".into(),
            kind: AssetKind::Skill,
            relative_path: "skills/hello-skill".into(),
            auth_type: None,
            detail: None,
        }
    }

    fn mcp_asset(name: &str, file: &str, auth: Option<&str>) -> AssetInfo {
        AssetInfo {
            id: format!("mcp:{name}"),
            name: name.into(),
            kind: AssetKind::Mcp,
            relative_path: format!("mcp/{file}"),
            auth_type: auth.map(str::to_string),
            detail: None,
        }
    }

    #[test]
    fn project_name_uses_final_segment() {
        assert_eq!(
            project_name_from_path(Path::new(r"C:\Projects\agent-sync")),
            "agent-sync"
        );
        assert_eq!(
            project_name_from_path(Path::new("/home/lin/projects/aerith")),
            "aerith"
        );
    }

    #[test]
    fn skill_enable_skips_when_real_target_exists() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let target = project
            .path()
            .join(".cursor")
            .join("skills")
            .join("hello-skill");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("owned.txt"), "user file").unwrap();

        let result = apply_asset(
            repo.path(),
            &skill_asset(),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::Skipped);
        assert!(result.enabled);
        assert_eq!(
            result.code.as_deref(),
            Some(status_code::SKILL_TARGET_UNMANAGED)
        );
        assert!(target.join("owned.txt").exists());
    }

    #[test]
    fn skill_enable_copies_and_stamps_marker_then_disable_removes() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let target = project
            .path()
            .join(".cursor")
            .join("skills")
            .join("hello-skill");

        let on = apply_asset(
            repo.path(),
            &skill_asset(),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(on.status, ApplyStatus::On);
        assert!(target.is_dir());
        assert!(!target
            .symlink_metadata()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false));
        let skill_md = fs::read_to_string(target.join("SKILL.md")).unwrap();
        assert!(has_agent_sync_marker(&skill_md));
        // Source library must stay unmarked.
        let src = fs::read_to_string(repo.path().join("skills/hello-skill/SKILL.md")).unwrap();
        assert!(!has_agent_sync_marker(&src));

        let off = apply_asset(
            repo.path(),
            &skill_asset(),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            false,
        );
        assert_eq!(off.status, ApplyStatus::Off);
        assert!(!target.exists());
    }

    #[test]
    fn skill_disable_skips_unmanaged_directory() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let target = project
            .path()
            .join(".cursor")
            .join("skills")
            .join("hello-skill");
        fs::create_dir_all(&target).unwrap();
        fs::write(
            target.join("SKILL.md"),
            "---\nname: hello-skill\n---\n\n# x\n",
        )
        .unwrap();

        let off = apply_asset(
            repo.path(),
            &skill_asset(),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            false,
        );
        assert_eq!(off.status, ApplyStatus::Skipped);
        assert!(target.join("SKILL.md").exists());
    }

    fn rule_asset(name: &str, file: &str) -> AssetInfo {
        AssetInfo {
            id: format!("rule:{name}"),
            name: name.into(),
            kind: AssetKind::Rule,
            relative_path: format!("rules/{file}"),
            auth_type: None,
            detail: None,
        }
    }

    #[test]
    fn rules_merge_rebuild_and_clear_for_claude_and_cursor() {
        let repo = fixture_repo();
        fs::write(repo.path().join("rules/alpha.md"), "# Alpha\n").unwrap();
        fs::write(repo.path().join("rules/beta.md"), "# Beta\n").unwrap();
        let home = tempfile::tempdir().unwrap();
        let a = rule_asset("alpha", "alpha.md");
        let b = rule_asset("beta", "beta.md");

        let claude_path = home.path().join(".claude").join("CLAUDE.md");
        let on = apply_rules_merge(
            repo.path(),
            &AgentKind::Claude,
            &Runtime::Native,
            Some(home.path()),
            &[a.clone(), b.clone()],
        )
        .unwrap();
        assert_eq!(on.status, ApplyStatus::On);
        let raw = fs::read_to_string(&claude_path).unwrap();
        assert!(has_agent_sync_marker(&raw));
        assert!(raw.contains("# Alpha") && raw.contains("# Beta"));

        let cursor_path = home.path().join(".cursor").join("rules").join("AGENTS.mdc");
        let cursor_on = apply_rules_merge(
            repo.path(),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(home.path()),
            &[a],
        )
        .unwrap();
        assert_eq!(cursor_on.status, ApplyStatus::On);
        assert!(!cursor_path.exists());

        let off = apply_rules_merge(
            repo.path(),
            &AgentKind::Claude,
            &Runtime::Native,
            Some(home.path()),
            &[],
        )
        .unwrap();
        assert_eq!(off.status, ApplyStatus::Off);
        assert!(!claude_path.exists());
    }

    #[test]
    fn rules_merge_skips_user_owned_file() {
        let repo = fixture_repo();
        fs::write(repo.path().join("rules/alpha.md"), "# Alpha\n").unwrap();
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(".claude").join("CLAUDE.md");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "# mine\n").unwrap();

        let result = apply_rules_merge(
            repo.path(),
            &AgentKind::Claude,
            &Runtime::Native,
            Some(home.path()),
            &[rule_asset("alpha", "alpha.md")],
        )
        .unwrap();
        assert_eq!(result.status, ApplyStatus::Skipped);
        assert_eq!(
            result.code.as_deref(),
            Some(status_code::RULES_FILE_USER_OWNED)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "# mine\n");
    }

    #[test]
    fn rule_asset_rejects_project_scope() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let result = apply_asset(
            repo.path(),
            &rule_asset("agents-core", "agents-core.md"),
            &AgentKind::Claude,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::Error);
        assert!(result
            .message
            .as_deref()
            .is_some_and(|message| message.contains("only apply to agents")));
    }

    #[test]
    fn codex_rule_global_is_skipped() {
        let repo = fixture_repo();
        let result = apply_asset(
            repo.path(),
            &rule_asset("agents-core", "agents-core.md"),
            &AgentKind::Codex,
            &Runtime::Native,
            None,
            true,
        );
        assert_eq!(result.status, ApplyStatus::Skipped);
        assert_eq!(
            result.code.as_deref(),
            Some(status_code::CODEX_NO_RULES_FILE)
        );
    }

    #[test]
    fn mcp_enable_merges_config_and_marks_managed() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let result = apply_asset(
            repo.path(),
            &mcp_asset("demo", "demo.json", Some("none")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::On);

        let cfg_path = project.path().join(".cursor").join("mcp.json");
        let raw = fs::read_to_string(cfg_path).unwrap();
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["mcpServers"]["demo"]["command"], json!("echo"));
        assert_eq!(value["mcpServers"]["demo"]["_agentSync"], json!(true));
    }

    #[test]
    fn mcp_enable_leaves_unmanaged_same_name() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let cfg_path = project.path().join(".cursor").join("mcp.json");
        fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
        let original = r#"{
          "mcpServers": {
            "demo": { "command": "keep-me", "args": ["--user"] }
          }
        }"#;
        fs::write(&cfg_path, original).unwrap();

        let result = apply_asset(
            repo.path(),
            &mcp_asset("demo", "demo.json", Some("none")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert!(!result.enabled);
        assert_eq!(result.status, ApplyStatus::Skipped);
        assert!(result
            .message
            .as_deref()
            .unwrap_or("")
            .contains("left untouched"));
        let raw = fs::read_to_string(&cfg_path).unwrap();
        assert!(raw.contains("keep-me"));
        assert!(!raw.contains("_agentSync"));
    }

    #[test]
    fn rename_drops_managed_key_and_refuses_unmanaged_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        fs::write(
            &path,
            r#"{"mcpServers":{"demo":{"command":"echo","_agentSync":true},"keep":{"command":"mine"}}}"#,
        )
        .unwrap();
        let err = json_mcp_key_blocked(&path, &Runtime::Native, "keep").unwrap_err();
        assert!(err.to_string().contains("left untouched"));
        assert!(json_mcp_key_blocked(&path, &Runtime::Native, "next").is_ok());
        drop_managed_json_mcp(&path, &Runtime::Native, "demo").unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("\"demo\""));
        assert!(raw.contains("keep"));
        assert!(!raw.contains("_agentSync"));
    }

    #[test]
    fn mcp_reapply_updates_existing_managed_entry() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let first = apply_asset(
            repo.path(),
            &mcp_asset("demo", "demo.json", Some("none")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(first.status, ApplyStatus::On);

        fs::write(
            repo.path().join("mcp/demo.json"),
            r#"{
              "name": "demo",
              "transport": "http",
              "url": "https://mcp.example.com/v2",
              "auth_type": "none"
            }"#,
        )
        .unwrap();
        let second = apply_asset(
            repo.path(),
            &mcp_asset("demo", "demo.json", Some("none")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(second.status, ApplyStatus::On);

        let value: Value = serde_json::from_str(
            &fs::read_to_string(project.path().join(".cursor").join("mcp.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(value["mcpServers"]["demo"]["type"], json!("http"));
        assert_eq!(
            value["mcpServers"]["demo"]["url"],
            json!("https://mcp.example.com/v2")
        );
        assert!(value["mcpServers"]["demo"].get("command").is_none());
    }

    #[test]
    fn mcp_enable_writes_remote_http_entry() {
        let repo = fixture_repo();
        fs::write(
            repo.path().join("mcp/remote.json"),
            r#"{
              "name": "remote",
              "transport": "http",
              "url": "https://mcp.example.com/mcp",
              "headers": { "Authorization": "Bearer x" },
              "auth_type": "none"
            }"#,
        )
        .unwrap();
        let project = tempfile::tempdir().unwrap();
        let result = apply_asset(
            repo.path(),
            &mcp_asset("remote", "remote.json", Some("none")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::On);

        let cfg_path = project.path().join(".cursor").join("mcp.json");
        let value: Value = serde_json::from_str(&fs::read_to_string(cfg_path).unwrap()).unwrap();
        assert_eq!(value["mcpServers"]["remote"]["type"], json!("http"));
        assert_eq!(
            value["mcpServers"]["remote"]["url"],
            json!("https://mcp.example.com/mcp")
        );
        assert_eq!(
            value["mcpServers"]["remote"]["headers"]["Authorization"],
            json!("Bearer x")
        );
        assert!(value["mcpServers"]["remote"].get("command").is_none());
        assert_eq!(value["mcpServers"]["remote"]["_agentSync"], json!(true));
    }

    #[test]
    fn mcp_oauth_marker_does_not_block_enable() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let result = apply_asset(
            repo.path(),
            &mcp_asset("needs-auth", "needs-auth.json", Some("oauth")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::On);
        assert!(result.enabled);
    }

    #[test]
    fn mcp_bearer_without_header_is_error() {
        let repo = fixture_repo();
        fs::write(
            repo.path().join("mcp/bearer-missing.json"),
            r#"{
              "name": "bearer-missing",
              "transport": "http",
              "url": "https://mcp.example.com/mcp",
              "auth_type": "bearer"
            }"#,
        )
        .unwrap();
        let project = tempfile::tempdir().unwrap();
        let result = apply_asset(
            repo.path(),
            &mcp_asset("bearer-missing", "bearer-missing.json", Some("bearer")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::Error);
        assert!(result
            .message
            .as_deref()
            .unwrap_or("")
            .contains("Bearer token"));
    }

    #[test]
    fn mcp_bearer_with_header_is_on_not_error() {
        let repo = fixture_repo();
        fs::write(
            repo.path().join("mcp/bearer.json"),
            r#"{
              "name": "bearer",
              "transport": "http",
              "url": "https://mcp.example.com/mcp",
              "headers": { "Authorization": "Bearer secret" },
              "auth_type": "bearer"
            }"#,
        )
        .unwrap();
        let project = tempfile::tempdir().unwrap();
        let result = apply_asset(
            repo.path(),
            &mcp_asset("bearer", "bearer.json", Some("bearer")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            true,
        );
        assert_eq!(result.status, ApplyStatus::On);
        assert!(result.enabled);
    }

    #[test]
    fn mcp_disable_removes_only_managed_entry() {
        let repo = fixture_repo();
        let project = tempfile::tempdir().unwrap();
        let cfg_path = project.path().join(".cursor").join("mcp.json");
        fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
        fs::write(
            &cfg_path,
            r#"{
              "mcpServers": {
                "demo": { "command": "echo", "_agentSync": true },
                "manual": { "command": "keep-me" }
              }
            }"#,
        )
        .unwrap();

        let result = apply_asset(
            repo.path(),
            &mcp_asset("demo", "demo.json", Some("none")),
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(project.path()),
            false,
        );
        assert_eq!(result.status, ApplyStatus::Off);

        let value: Value = serde_json::from_str(&fs::read_to_string(cfg_path).unwrap()).unwrap();
        assert!(value["mcpServers"].get("demo").is_none());
        assert_eq!(value["mcpServers"]["manual"]["command"], json!("keep-me"));
    }

    #[test]
    fn read_merged_rule_returns_global_paths() {
        let home = tempfile::tempdir().unwrap();
        let claude = home.path().join(".claude").join("CLAUDE.md");
        fs::create_dir_all(claude.parent().unwrap()).unwrap();
        fs::write(&claude, "claude body\n").unwrap();

        let view = read_merged_rule(&AgentKind::Claude, &Runtime::Native, home.path()).unwrap();
        assert!(norm_path(&view.path).ends_with(".claude/CLAUDE.md"));
        assert_eq!(view.content.as_deref(), Some("claude body\n"));

        assert!(read_merged_rule(&AgentKind::Codex, &Runtime::Native, home.path()).is_err());

        let cursor = read_merged_rule(&AgentKind::Cursor, &Runtime::Native, home.path()).unwrap();
        assert!(norm_path(&cursor.path).ends_with(".cursor/rules/AGENTS.mdc"));

        let pi = read_merged_rule(&AgentKind::Pi, &Runtime::Native, home.path()).unwrap();
        assert!(norm_path(&pi.path).ends_with(".pi/agent/AGENTS.md"));
    }

    fn norm_path(path: &str) -> String {
        path.replace('\\', "/")
    }

    fn rule(name: &str) -> AssetInfo {
        AssetInfo {
            id: format!("rule:{name}"),
            name: name.into(),
            kind: AssetKind::Rule,
            relative_path: format!("rules/{name}.md"),
            auth_type: None,
            detail: None,
        }
    }

    #[test]
    fn sort_rules_follows_saved_order_and_appends_the_rest_by_name() {
        let mut rules = vec![rule("b"), rule("a"), rule("c")];
        sort_rules(&mut rules, &["rule:c".into(), "rule:a".into()]);
        let names: Vec<_> = rules.iter().map(|rule| rule.name.as_str()).collect();
        assert_eq!(names, vec!["c", "a", "b"]);

        let mut unnamed = vec![rule("b"), rule("a")];
        sort_rules(&mut unnamed, &[]);
        assert_eq!(unnamed[0].name, "a");

        let normalized = normalize_rule_order(
            &rules,
            &["rule:b".into(), "missing".into(), "rule:b".into()],
        );
        assert_eq!(
            normalized,
            vec![
                "rule:b".to_string(),
                "rule:a".to_string(),
                "rule:c".to_string()
            ]
        );
    }

    #[test]
    fn project_mcp_rename_helpers_respect_markers() {
        let project = tempfile::tempdir().unwrap();
        let cfg = project.path().join(".mcp.json");
        fs::write(
            &cfg,
            r#"{"mcpServers":{"old":{"command":"echo","_agentSync":true},"mine":{"command":"x"}}}"#,
        )
        .unwrap();

        assert!(mcp_key_blocked(
            &AgentKind::Claude,
            &Runtime::Native,
            Some(project.path()),
            "mine"
        )
        .is_err());

        drop_managed_mcp(
            &AgentKind::Claude,
            &Runtime::Native,
            Some(project.path()),
            "old",
        )
        .unwrap();
        let value: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(value["mcpServers"].get("old").is_none());
        assert!(value["mcpServers"].get("mine").is_some());
    }
}
