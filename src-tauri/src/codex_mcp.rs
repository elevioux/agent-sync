//! Codex MCP lives in `~/.codex/config.toml` under `[mcp_servers.<name>]` (TOML).
//! Managed entries are marked with a leading comment `# agent-sync: managed`
//! so Codex does not see unknown keys.

use crate::error::{AppError, AppResult};
use crate::models::McpManifest;
use crate::runtime;
use std::path::Path;
use toml_edit::{value, Array, DocumentMut, InlineTable, Item, Table, Value};

pub const MANAGED_PREFIX: &str = "# agent-sync: managed\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexMcpEntry {
    pub name: String,
    pub detail: String,
    pub managed: bool,
}

pub fn list_entries(
    path: &Path,
    runtime: &crate::models::Runtime,
) -> AppResult<Vec<CodexMcpEntry>> {
    let Some(raw) = runtime::read_text_file(path, runtime)? else {
        return Ok(vec![]);
    };
    let doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| AppError::msg(format!("Invalid Codex config.toml: {e}")))?;
    let Some(servers) = doc.get("mcp_servers").and_then(|v| v.as_table()) else {
        return Ok(vec![]);
    };

    let mut out = Vec::new();
    for (name, item) in servers.iter() {
        let Some(table) = item.as_table() else {
            continue;
        };
        let managed = is_managed_table(table);
        let url = table
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let command = table
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let detail = if !url.is_empty() {
            format!("url: {url}")
        } else if !command.is_empty() {
            format!("command: {command}")
        } else {
            "Codex MCP".into()
        };
        out.push(CodexMcpEntry {
            name: name.to_string(),
            detail,
            managed,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn upsert_entry(
    path: &Path,
    runtime: &crate::models::Runtime,
    manifest: &McpManifest,
) -> AppResult<Vec<String>> {
    let mut doc = load_or_empty(path, runtime)?;
    let servers = ensure_mcp_servers(&mut doc)?;
    if let Some(existing) = servers.get(&manifest.name) {
        let managed = existing.as_table().map(is_managed_table).unwrap_or(false);
        if !managed {
            return Err(AppError::msg(
                "MCP entry exists without Agent Sync marker; left untouched.",
            ));
        }
    }
    // Drop previous managed table (and nested children stored under same key).
    servers.remove(&manifest.name);

    let mut table = Table::new();
    table.decor_mut().set_prefix(MANAGED_PREFIX);

    // Source-specific keys (cwd, bearer_token_env_var, timeouts …) come back
    // verbatim when the entry was imported from a Codex config.
    let mut dropped = Vec::new();
    if manifest.extra_format.as_deref() == Some(crate::mcp_fields::FORMAT_TOML) {
        for (key, value) in &manifest.extra {
            if let Some(item) = crate::mcp_fields::json_to_toml_item(value) {
                table.insert(key, item);
            }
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
        table.insert("url", value(url));
        if !manifest.headers.is_empty() {
            let mut headers = InlineTable::new();
            let mut keys: Vec<_> = manifest.headers.keys().cloned().collect();
            keys.sort();
            for key in keys {
                if let Some(val) = manifest.headers.get(&key) {
                    headers.insert(key.as_str(), Value::from(val.as_str()));
                }
            }
            table.insert("http_headers", Item::Value(Value::InlineTable(headers)));
        }
    } else {
        let cmd = manifest
            .command
            .as_ref()
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
            .ok_or_else(|| AppError::msg("MCP command is required for stdio transport"))?;
        table.insert("command", value(cmd));
        if !manifest.args.is_empty() {
            let mut arr = Array::new();
            for arg in &manifest.args {
                arr.push(arg.as_str());
            }
            table.insert("args", Item::Value(Value::Array(arr)));
        }
        if !manifest.env.is_empty() {
            let mut env = InlineTable::new();
            let mut keys: Vec<_> = manifest.env.keys().cloned().collect();
            keys.sort();
            for key in keys {
                if let Some(val) = manifest.env.get(&key) {
                    env.insert(key.as_str(), Value::from(val.as_str()));
                }
            }
            table.insert("env", Item::Value(Value::InlineTable(env)));
        }
    }

    servers.insert(&manifest.name, Item::Table(table));
    write_doc(path, runtime, &doc).map(|()| dropped)
}

pub fn key_blocked(path: &Path, runtime: &crate::models::Runtime, name: &str) -> AppResult<()> {
    let Some(raw) = runtime::read_text_file(path, runtime)? else {
        return Ok(());
    };
    if raw.trim().is_empty() {
        return Ok(());
    }
    let doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| AppError::msg(format!("Invalid Codex config.toml: {e}")))?;
    let Some(servers) = doc.get("mcp_servers").and_then(|v| v.as_table()) else {
        return Ok(());
    };
    let Some(item) = servers.get(name) else {
        return Ok(());
    };
    let managed = item.as_table().map(is_managed_table).unwrap_or(false);
    if !managed {
        return Err(AppError::msg(
            "MCP entry exists without Agent Sync marker; left untouched.",
        ));
    }
    Ok(())
}

pub fn drop_managed(path: &Path, runtime: &crate::models::Runtime, name: &str) -> AppResult<()> {
    let Some(raw) = runtime::read_text_file(path, runtime)? else {
        return Ok(());
    };
    if raw.trim().is_empty() {
        return Ok(());
    }
    let mut doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| AppError::msg(format!("Invalid Codex config.toml: {e}")))?;
    let Some(servers) = doc.get_mut("mcp_servers").and_then(|v| v.as_table_mut()) else {
        return Ok(());
    };
    let Some(item) = servers.get(name) else {
        return Ok(());
    };
    let managed = item.as_table().map(is_managed_table).unwrap_or(false);
    if !managed {
        return Ok(());
    }
    servers.remove(name);
    write_doc(path, runtime, &doc)
}

pub fn remove_entry(path: &Path, runtime: &crate::models::Runtime, name: &str) -> AppResult<()> {
    let Some(raw) = runtime::read_text_file(path, runtime)? else {
        return Ok(());
    };
    let mut doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| AppError::msg(format!("Invalid Codex config.toml: {e}")))?;
    let Some(servers) = doc.get_mut("mcp_servers").and_then(|v| v.as_table_mut()) else {
        return Ok(());
    };
    let Some(item) = servers.get(name) else {
        return Ok(());
    };
    let managed = item.as_table().map(is_managed_table).unwrap_or(false);
    if !managed {
        return Err(AppError::msg(
            "MCP entry exists without Agent Sync marker; skipped removal.",
        ));
    }
    servers.remove(name);
    write_doc(path, runtime, &doc)
}

fn is_managed_table(table: &Table) -> bool {
    table
        .decor()
        .prefix()
        .and_then(|p| p.as_str())
        .map(|s| s.contains("agent-sync"))
        .unwrap_or(false)
}

fn load_or_empty(path: &Path, runtime: &crate::models::Runtime) -> AppResult<DocumentMut> {
    match runtime::read_text_file(path, runtime)? {
        None => Ok(DocumentMut::new()),
        Some(raw) if raw.trim().is_empty() => Ok(DocumentMut::new()),
        Some(raw) => raw
            .parse::<DocumentMut>()
            .map_err(|e| AppError::msg(format!("Invalid Codex config.toml: {e}"))),
    }
}

fn ensure_mcp_servers(doc: &mut DocumentMut) -> AppResult<&mut Table> {
    if doc.get("mcp_servers").is_none() {
        doc.insert("mcp_servers", Item::Table(Table::new()));
    }
    doc.get_mut("mcp_servers")
        .and_then(|v| v.as_table_mut())
        .ok_or_else(|| AppError::msg("mcp_servers must be a table"))
}

fn write_doc(path: &Path, runtime: &crate::models::Runtime, doc: &DocumentMut) -> AppResult<()> {
    runtime::write_text_file(path, &doc.to_string(), runtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Runtime;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn upsert_remote_and_list_skips_managed_for_external() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            r#"
model = "gpt"

[mcp_servers.manual]
url = "https://example.com/manual"
"#,
        )
        .unwrap();

        let mut headers = HashMap::new();
        headers.insert("Authorization".into(), "Bearer tok".into());
        upsert_entry(
            &path,
            &Runtime::Native,
            &McpManifest {
                name: "lazy".into(),
                transport: Some("http".into()),
                command: None,
                args: vec![],
                env: Default::default(),
                url: Some("https://www.ilazyape.com/mcp".into()),
                headers,
                auth_type: Some("bearer".into()),
                auth_hint: None,
                ..Default::default()
            },
        )
        .unwrap();

        let entries = list_entries(&path, &Runtime::Native).unwrap();
        let manual = entries.iter().find(|e| e.name == "manual").unwrap();
        assert!(!manual.managed);
        let lazy = entries.iter().find(|e| e.name == "lazy").unwrap();
        assert!(lazy.managed);
        assert!(lazy.detail.contains("ilazyape.com"));

        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("agent-sync: managed"));
        assert!(raw.contains("Authorization"));
        assert!(raw.contains("model = \"gpt\""));

        remove_entry(&path, &Runtime::Native, "lazy").unwrap();
        let entries = list_entries(&path, &Runtime::Native).unwrap();
        assert!(entries.iter().all(|e| e.name != "lazy"));
        assert!(entries.iter().any(|e| e.name == "manual"));
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("model = \"gpt\""));
    }

    #[test]
    fn remove_refuses_unmanaged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            r#"
[mcp_servers.manual]
url = "https://example.com/manual"
"#,
        )
        .unwrap();
        let err = remove_entry(&path, &Runtime::Native, "manual").unwrap_err();
        assert!(err.to_string().contains("without Agent Sync marker"));
    }

    #[test]
    fn upsert_refuses_unmanaged_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let original = "\
[mcp_servers.manual]
command = \"keep-me\"
";
        fs::write(&path, original).unwrap();
        let err = upsert_entry(
            &path,
            &Runtime::Native,
            &McpManifest {
                name: "manual".into(),
                transport: Some("stdio".into()),
                command: Some("echo".into()),
                args: vec![],
                env: Default::default(),
                url: None,
                headers: HashMap::new(),
                auth_type: Some("none".into()),
                auth_hint: None,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("left untouched"));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}
