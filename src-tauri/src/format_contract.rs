//! Round-trip official agent MCP samples.
//!
//! Samples are written from published schemas, not from this repo's writer:
//! - Codex: https://learn.chatgpt.com/docs/config-file/config-reference
//! - Cursor: https://cursor.com/docs/mcp
//! - Claude Code project `.mcp.json` and user `~/.claude.json`: https://code.claude.com/docs/en/mcp
//! - Pi: https://docs.pi.dev/latest/mcp
//!
//! Enabling a library MCP must add one managed entry and leave every other
//! official field in place. The Claude user sample is applied through the same
//! JSON writer, at a temp project path, so the test never touches the real
//! `~/.claude.json`.

use crate::apply;
use crate::import_asset::{import_mcp_to, save_mcp_to};
use crate::models::{status_code, AgentKind, ApplyStatus, AssetInfo, AssetKind, McpManifest, Runtime};
use crate::scan;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::DocumentMut;

const CODEX_SAMPLE: &str = include_str!("../fixtures/codex-config.toml");
const CURSOR_SAMPLE: &str = include_str!("../fixtures/cursor-mcp.json");
const CLAUDE_PROJECT_SAMPLE: &str = include_str!("../fixtures/claude-project.mcp.json");
const CLAUDE_USER_SAMPLE: &str = include_str!("../fixtures/claude-user.json");
const PI_SAMPLE: &str = include_str!("../fixtures/pi-mcp.json");

fn library_http() -> McpManifest {
    let mut headers = std::collections::HashMap::new();
    headers.insert("Authorization".into(), "Bearer library-token".into());
    McpManifest {
        name: "library-http".into(),
        transport: Some("http".into()),
        command: None,
        args: vec![],
        env: Default::default(),
        url: Some("https://example.com/library/mcp".into()),
        headers,
        auth_type: Some("bearer".into()),
        auth_hint: None,
        ..Default::default()
    }
}

fn library_asset(repo: &Path) -> AssetInfo {
    scan::scan_repo(repo)
        .unwrap()
        .into_iter()
        .find(|asset| asset.kind == AssetKind::Mcp && asset.name == "library-http")
        .unwrap()
}

fn enable(repo: &Path, project: &Path, agent: AgentKind) {
    save_mcp_to(repo, &library_http(), true).unwrap();
    let asset = library_asset(repo);
    let toggle = apply::apply_asset(repo, &asset, &agent, &Runtime::Native, Some(project), true);
    assert_eq!(toggle.status, ApplyStatus::On, "{:?}", toggle.message);
}

fn disable(repo: &Path, project: &Path, agent: AgentKind) {
    let asset = library_asset(repo);
    let toggle = apply::apply_asset(repo, &asset, &agent, &Runtime::Native, Some(project), false);
    assert_eq!(toggle.status, ApplyStatus::Off, "{:?}", toggle.message);
}

fn mcp_asset(repo: &Path, name: &str) -> AssetInfo {
    scan::scan_repo(repo)
        .unwrap()
        .into_iter()
        .find(|asset| asset.kind == AssetKind::Mcp && asset.name == name)
        .unwrap_or_else(|| panic!("missing mcp {name}"))
}

fn layout() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let project = tmp.path().join("project");
    fs::create_dir_all(repo.join("mcp")).unwrap();
    fs::create_dir_all(&project).unwrap();
    (tmp, repo, project)
}

#[test]
fn codex_sample_keeps_official_fields_when_library_mcp_is_enabled() {
    let (_tmp, repo, project) = layout();
    let path = project.join(".codex").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, CODEX_SAMPLE).unwrap();

    enable(&repo, &project, AgentKind::Codex);

    let raw = fs::read_to_string(&path).unwrap();
    let doc = raw.parse::<DocumentMut>().unwrap();
    assert_eq!(doc["model"].as_str(), Some("gpt-5.1-codex"));

    let docs = doc["mcp_servers"]["docs"].as_table().unwrap();
    assert_eq!(docs["command"].as_str(), Some("docs-server"));
    assert_eq!(docs["cwd"].as_str(), Some("/tmp/docs-server"));
    assert_eq!(docs["enabled"].as_bool(), Some(true));
    assert_eq!(docs["env"]["API_KEY"].as_str(), Some("value"));

    let github = doc["mcp_servers"]["github"].as_table().unwrap();
    assert_eq!(
        github["url"].as_str(),
        Some("https://github-mcp.example.com/mcp")
    );
    assert_eq!(
        github["bearer_token_env_var"].as_str(),
        Some("GITHUB_TOKEN")
    );
    assert_eq!(github["http_headers"]["X-Example"].as_str(), Some("value"));
    assert_eq!(
        github["env_http_headers"]["X-Auth"].as_str(),
        Some("AUTH_ENV")
    );

    let added = doc["mcp_servers"]["library-http"].as_table().unwrap();
    assert_eq!(
        added["url"].as_str(),
        Some("https://example.com/library/mcp")
    );
    assert_eq!(
        added["http_headers"]["Authorization"].as_str(),
        Some("Bearer library-token")
    );
    let prefix = added
        .decor()
        .prefix()
        .and_then(|p| p.as_str())
        .unwrap_or("");
    assert!(prefix.contains("agent-sync: managed"));

    disable(&repo, &project, AgentKind::Codex);
    let raw = fs::read_to_string(&path).unwrap();
    let doc = raw.parse::<DocumentMut>().unwrap();
    assert!(doc["mcp_servers"].get("library-http").is_none());
    assert!(doc["mcp_servers"].get("github").is_some());
    assert_eq!(doc["model"].as_str(), Some("gpt-5.1-codex"));
}

#[test]
fn cursor_sample_keeps_auth_and_env_file() {
    let (_tmp, repo, project) = layout();
    let path = project.join(".cursor").join("mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, CURSOR_SAMPLE).unwrap();

    enable(&repo, &project, AgentKind::Cursor);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["mcpServers"]["local-docs"]["envFile"], json!(".env"));
    assert_eq!(
        value["mcpServers"]["local-docs"]["env"]["API_KEY"],
        json!("value")
    );
    assert_eq!(
        value["mcpServers"]["remote-api"]["auth"]["CLIENT_ID"],
        json!("client-id")
    );
    assert_eq!(
        value["mcpServers"]["remote-api"]["auth"]["scopes"],
        json!(["read", "write"])
    );
    assert_eq!(
        value["mcpServers"]["remote-api"]["headers"]["API_KEY"],
        json!("value")
    );
    let added = &value["mcpServers"]["library-http"];
    assert_eq!(added["url"], json!("https://example.com/library/mcp"));
    assert_eq!(
        added["headers"]["Authorization"],
        json!("Bearer library-token")
    );
    assert_eq!(added["_agentSync"], json!(true));

    disable(&repo, &project, AgentKind::Cursor);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(value["mcpServers"].get("library-http").is_none());
    assert!(value["mcpServers"].get("remote-api").is_some());
}

#[test]
fn claude_project_sample_keeps_type_and_env_expansion() {
    let (_tmp, repo, project) = layout();
    let path = project.join(".mcp.json");
    fs::write(&path, CLAUDE_PROJECT_SAMPLE).unwrap();

    enable(&repo, &project, AgentKind::Claude);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["mcpServers"]["api-server"]["type"], json!("http"));
    assert_eq!(
        value["mcpServers"]["api-server"]["url"],
        json!("${API_BASE_URL:-https://api.example.com}/mcp")
    );
    assert_eq!(
        value["mcpServers"]["api-server"]["headers"]["Authorization"],
        json!("Bearer ${API_KEY}")
    );
    assert_eq!(value["mcpServers"]["playwright"]["type"], json!("stdio"));
    assert_eq!(
        value["mcpServers"]["playwright"]["args"],
        json!(["-y", "@playwright/mcp@latest"])
    );
    // Claude Code rejects a url entry that has no type.
    assert_eq!(value["mcpServers"]["library-http"]["type"], json!("http"));
    assert_eq!(
        value["mcpServers"]["library-http"]["url"],
        json!("https://example.com/library/mcp")
    );

    disable(&repo, &project, AgentKind::Claude);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(value["mcpServers"].get("library-http").is_none());
    assert_eq!(value["mcpServers"]["playwright"]["type"], json!("stdio"));
}

#[test]
fn claude_user_sample_keeps_projects_and_top_level_keys() {
    let (_tmp, repo, project) = layout();
    // Same writer as ~/.claude.json (top-level mcpServers). Project path keeps
    // the test off the real home file.
    let path = project.join(".mcp.json");
    fs::write(&path, CLAUDE_USER_SAMPLE).unwrap();

    enable(&repo, &project, AgentKind::Claude);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["numStartups"], json!(3));
    assert_eq!(
        value["projects"]["/tmp/demo"]["mcpServers"]["stripe"]["url"],
        json!("https://mcp.stripe.com")
    );
    assert_eq!(
        value["mcpServers"]["hubspot"]["url"],
        json!("https://mcp.hubspot.com/anthropic")
    );
    assert_eq!(value["mcpServers"]["library-http"]["type"], json!("http"));

    disable(&repo, &project, AgentKind::Claude);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["numStartups"], json!(3));
    assert!(value["mcpServers"].get("library-http").is_none());
    assert!(value["projects"]["/tmp/demo"]["mcpServers"]
        .get("stripe")
        .is_some());
}

#[test]
fn pi_sample_keeps_stdio_env_and_http_description() {
    let (_tmp, repo, project) = layout();
    let path = project.join(".pi").join("mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, PI_SAMPLE).unwrap();

    enable(&repo, &project, AgentKind::Pi);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["mcpServers"]["filesystem"]["env"]["ROOT"], json!("."));
    assert_eq!(
        value["mcpServers"]["filesystem"]["args"],
        json!(["-y", "@modelcontextprotocol/server-filesystem", "."])
    );
    assert_eq!(
        value["mcpServers"]["docs"]["description"],
        json!("Search and read the product documentation")
    );
    assert_eq!(
        value["mcpServers"]["docs"]["headers"]["Authorization"],
        json!("Bearer ${DOCS_TOKEN}")
    );
    assert_eq!(value["mcpServers"]["library-http"]["type"], json!("http"));
    assert_eq!(
        value["mcpServers"]["library-http"]["_agentSync"],
        json!(true)
    );

    disable(&repo, &project, AgentKind::Pi);
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(value["mcpServers"].get("library-http").is_none());
    assert!(value["mcpServers"].get("docs").is_some());
}

#[test]
fn imported_codex_toml_round_trips_fields_this_tool_does_not_model() {
    let (tmp, repo, project) = layout();
    let source = tmp.path().join("config.toml");
    fs::write(&source, CODEX_SAMPLE).unwrap();
    let imported = import_mcp_to(&repo, &source, false).unwrap();
    assert_eq!(imported.len(), 2);
    assert!(imported.iter().all(|entry| !entry.disabled));

    // Fresh target so no unmanaged entry of the same name blocks the write.
    let target = project.join(".codex").join("config.toml");
    fs::create_dir_all(target.parent().unwrap()).unwrap();

    for name in ["docs", "github"] {
        let asset = mcp_asset(&repo, name);
        let toggle = apply::apply_asset(
            &repo,
            &asset,
            &AgentKind::Codex,
            &Runtime::Native,
            Some(&project),
            true,
        );
        assert_eq!(toggle.status, ApplyStatus::On, "{:?}", toggle.message);
        assert!(toggle.code.is_none(), "{:?}", toggle.code);
    }

    let doc = fs::read_to_string(&target)
        .unwrap()
        .parse::<DocumentMut>()
        .unwrap();
    let docs = doc["mcp_servers"]["docs"].as_table().unwrap();
    assert_eq!(docs["command"].as_str(), Some("docs-server"));
    assert_eq!(
        docs["args"].as_array().map(|args| args.len()),
        Some(2)
    );
    assert_eq!(docs["cwd"].as_str(), Some("/tmp/docs-server"));
    assert_eq!(docs["env"]["API_KEY"].as_str(), Some("value"));

    let github = doc["mcp_servers"]["github"].as_table().unwrap();
    assert_eq!(
        github["url"].as_str(),
        Some("https://github-mcp.example.com/mcp")
    );
    assert_eq!(
        github["bearer_token_env_var"].as_str(),
        Some("GITHUB_TOKEN")
    );
    assert_eq!(github["http_headers"]["X-Example"].as_str(), Some("value"));
    assert_eq!(
        github["env_http_headers"]["X-Auth"].as_str(),
        Some("AUTH_ENV")
    );
}

#[test]
fn imported_cursor_json_keeps_env_file_and_auth() {
    let (tmp, repo, project) = layout();
    let source = tmp.path().join("mcp.json");
    fs::write(&source, CURSOR_SAMPLE).unwrap();
    import_mcp_to(&repo, &source, false).unwrap();

    let target = project.join(".cursor").join("mcp.json");
    fs::create_dir_all(target.parent().unwrap()).unwrap();

    for name in ["local-docs", "remote-api"] {
        let asset = mcp_asset(&repo, name);
        let toggle = apply::apply_asset(
            &repo,
            &asset,
            &AgentKind::Cursor,
            &Runtime::Native,
            Some(&project),
            true,
        );
        assert_eq!(toggle.status, ApplyStatus::On, "{:?}", toggle.message);
        assert!(toggle.code.is_none(), "{:?}", toggle.code);
    }

    let value: Value = serde_json::from_str(&fs::read_to_string(&target).unwrap()).unwrap();
    assert_eq!(value["mcpServers"]["local-docs"]["envFile"], json!(".env"));
    assert_eq!(
        value["mcpServers"]["local-docs"]["env"]["API_KEY"],
        json!("value")
    );
    assert_eq!(value["mcpServers"]["local-docs"]["_agentSync"], json!(true));
    assert_eq!(
        value["mcpServers"]["remote-api"]["auth"]["CLIENT_ID"],
        json!("client-id")
    );
    assert_eq!(
        value["mcpServers"]["remote-api"]["auth"]["scopes"],
        json!(["read", "write"])
    );
    assert_eq!(
        value["mcpServers"]["remote-api"]["headers"]["API_KEY"],
        json!("value")
    );
}

#[test]
fn codex_only_fields_are_reported_when_applied_to_a_json_target() {
    let (tmp, repo, project) = layout();
    let source = tmp.path().join("config.toml");
    fs::write(&source, CODEX_SAMPLE).unwrap();
    import_mcp_to(&repo, &source, false).unwrap();

    let asset = mcp_asset(&repo, "docs");
    let toggle = apply::apply_asset(
        &repo,
        &asset,
        &AgentKind::Claude,
        &Runtime::Native,
        Some(&project),
        true,
    );
    assert_eq!(toggle.status, ApplyStatus::On, "{:?}", toggle.message);
    assert_eq!(
        toggle.code.as_deref(),
        Some(status_code::MCP_FIELDS_DROPPED)
    );

    let value: Value =
        serde_json::from_str(&fs::read_to_string(project.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(value["mcpServers"]["docs"]["command"], json!("docs-server"));
    assert!(value["mcpServers"]["docs"].get("cwd").is_none());
}