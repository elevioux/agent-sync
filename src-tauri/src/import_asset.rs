use crate::catalog::{self, CatalogEntry};
use crate::error::{AppError, AppResult};
use crate::frontmatter;
use crate::mcp_fields;
use crate::models::{AssetKind, McpManifest};
use crate::path_util;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Table};

/// Import a skill directory (or a markdown file) into the library.
pub fn import_skill(source: &Path, replace: bool) -> AppResult<PathBuf> {
    let repo = path_util::unified_repo_dir()?;
    import_skill_to(&repo, source, replace)
}

pub fn import_skill_to(repo: &Path, source: &Path, replace: bool) -> AppResult<PathBuf> {
    if !source.exists() {
        return Err(AppError::msg(format!(
            "Source not found: {}",
            source.display()
        )));
    }

    let (name, copy_root) = resolve_skill_source(source)?;
    validate_skill_payload(&copy_root)?;
    let (catalog, _) = catalog::ensure(repo)?;
    if let Some(existing) = catalog
        .assets
        .iter()
        .find(|asset| asset.kind == AssetKind::Skill && asset.name == name)
    {
        if !replace {
            return Err(AppError::msg(catalog::exists_message(
                AssetKind::Skill,
                &name,
            )));
        }
        let dest = repo.join(&existing.path);
        clear_path(&dest)?;
        copy_skill_payload(&copy_root, &dest)?;
        return Ok(dest);
    }

    let id = uuid::Uuid::new_v4().to_string();
    let rel = format!("skills/{id}");
    let dest = repo.join(&rel);
    copy_skill_payload(&copy_root, &dest)?;
    catalog::insert(
        repo,
        CatalogEntry {
            id,
            kind: AssetKind::Skill,
            name,
            path: rel,
        },
    )?;
    Ok(dest)
}

/// Strict validation for a skill folder before it enters the library.
fn validate_skill_payload(skill_root: &Path) -> AppResult<()> {
    if !skill_root.is_dir() {
        return Err(AppError::msg(
            "Standalone markdown is not a skill. Pick a folder containing SKILL.md.",
        ));
    }
    let skill_md = skill_root.join("SKILL.md");
    if !skill_md.is_file() {
        return Err(AppError::msg(format!(
            "SKILL.md not found in {}. A skill must be a folder containing SKILL.md.",
            skill_root.display()
        )));
    }
    let raw = fs::read_to_string(&skill_md).map_err(|err| {
        AppError::msg(format!(
            "Cannot read {} as UTF-8 text: {err}",
            skill_md.display()
        ))
    })?;
    let meta = frontmatter::skill_frontmatter(&raw).ok_or_else(|| {
        AppError::msg(format!(
            "{} must start and end with YAML frontmatter (---).",
            skill_md.display()
        ))
    })?;
    let name = meta.name.unwrap_or_default();
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::msg("SKILL.md is missing required field: name"));
    }
    if !valid_skill_name(name) {
        return Err(AppError::msg(format!(
            "Invalid skill name '{name}': use lowercase letters, numbers, and hyphens (max 64)."
        )));
    }
    let description = meta.description.unwrap_or_default();
    let description = description.trim();
    if description.is_empty() {
        return Err(AppError::msg(
            "SKILL.md is missing required field: description",
        ));
    }
    if description.chars().count() > 1024 {
        return Err(AppError::msg(
            "Skill description must be 1-1024 characters.",
        ));
    }
    Ok(())
}

fn valid_skill_name(name: &str) -> bool {
    let length = name.chars().count();
    if length == 0 || length > 64 {
        return false;
    }
    if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return false;
    }
    name.chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

fn copy_skill_payload(copy_root: &Path, dest: &Path) -> AppResult<()> {
    if copy_root.is_dir() {
        copy_dir_recursive(copy_root, dest)?;
    } else {
        fs::create_dir_all(dest)?;
        let file_name = copy_root
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "SKILL.md".into());
        fs::copy(copy_root, dest.join(file_name))?;
    }
    Ok(())
}

fn clear_path(dest: &Path) -> AppResult<()> {
    if !dest.exists() {
        return Ok(());
    }
    if dest.is_dir() {
        fs::remove_dir_all(dest)?;
    } else {
        fs::remove_file(dest)?;
    }
    Ok(())
}

fn resolve_skill_source(source: &Path) -> AppResult<(String, PathBuf)> {
    if source.is_dir() {
        let name = source
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::msg("Cannot determine skill name from folder"))?;
        let name = sanitize_name(&name)?;
        return Ok((name, source.to_path_buf()));
    }

    if source.is_file() {
        let file_name = source
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let lower = file_name.to_ascii_lowercase();
        if !lower.ends_with(".md") {
            return Err(AppError::msg(
                "Pick a skill folder, or a markdown (.md) file.",
            ));
        }

        if lower == "skill.md" {
            if let Some(parent) = source.parent() {
                if let Some(parent_name) =
                    parent.file_name().map(|s| s.to_string_lossy().to_string())
                {
                    if sanitize_name(&parent_name).is_ok() {
                        return Ok((sanitize_name(&parent_name)?, parent.to_path_buf()));
                    }
                }
            }
        }

        let stem = source
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".into());
        let name = sanitize_name(&stem)?;
        return Ok((name, source.to_path_buf()));
    }

    Err(AppError::msg("Source must be a folder or a markdown file"))
}

fn sanitize_name(name: &str) -> AppResult<String> {
    sanitize_named(name, "name")
}

fn sanitize_named(name: &str, kind: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg(format!("{kind} is empty")));
    }
    if trimmed.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err(AppError::msg(format!("Invalid {kind} '{trimmed}'")));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(AppError::msg(format!("Invalid {kind}")));
    }
    Ok(trimmed.to_string())
}

/// Import an MCP file into the library.
///
/// `.toml` files are read as a Codex `config.toml` (`[mcp_servers.*]`); anything
/// else is read as a JSON `mcpServers` object (Claude / Cursor / Pi).
pub fn import_mcp(source: &Path, replace: bool) -> AppResult<Vec<ImportedMcp>> {
    let repo = path_util::unified_repo_dir()?;
    import_mcp_to(&repo, source, replace)
}

/// One imported MCP entry and whether its source config marked it disabled.
#[derive(Debug, Clone)]
pub struct ImportedMcp {
    pub name: String,
    pub disabled: bool,
}

pub fn import_mcp_to(repo: &Path, source: &Path, replace: bool) -> AppResult<Vec<ImportedMcp>> {
    if !source.is_file() {
        return Err(AppError::msg("Pick an MCP manifest .json or Codex .toml file"));
    }
    let raw = fs::read_to_string(source)?;
    let entries = parse_mcp_source(source, &raw)?;
    let mut names = HashSet::new();
    let (catalog, _) = catalog::ensure(repo)?;
    for entry in &entries {
        let name = sanitize_named(&entry.manifest.name, "MCP name")?;
        if !names.insert(name.clone()) {
            return Err(AppError::msg(format!("Duplicate MCP name '{name}'")));
        }
        let exists = catalog
            .assets
            .iter()
            .any(|asset| asset.kind == AssetKind::Mcp && asset.name == name);
        if exists && !replace {
            return Err(AppError::msg(catalog::exists_message(
                AssetKind::Mcp,
                &name,
            )));
        }
    }
    if entries.is_empty() {
        return Err(AppError::msg("mcpServers is empty"));
    }
    let mut imported = Vec::new();
    for entry in &entries {
        save_mcp_to(repo, &entry.manifest, replace)?;
        imported.push(ImportedMcp {
            name: entry.manifest.name.clone(),
            disabled: entry.disabled,
        });
    }
    Ok(imported)
}

/// Dispatch on the file extension: `.toml` is Codex, everything else is JSON.
fn parse_mcp_source(source: &Path, raw: &str) -> AppResult<Vec<ImportedMcpEntry>> {
    let is_toml = source
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("toml"))
        .unwrap_or(false);
    if is_toml {
        codex_toml_entries(raw)
    } else {
        json_mcp_entries(raw)
    }
}

struct ImportedMcpEntry {
    manifest: McpManifest,
    disabled: bool,
}

/// JSON `mcpServers`: the object key is the server name.
fn json_mcp_entries(raw: &str) -> AppResult<Vec<ImportedMcpEntry>> {
    let value: Value =
        serde_json::from_str(raw).map_err(|e| AppError::msg(format!("Invalid MCP JSON: {e}")))?;

    let servers = value
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .ok_or_else(|| AppError::msg("MCP JSON must contain an mcpServers object"))?;
    if servers.is_empty() {
        return Err(AppError::msg("mcpServers is empty"));
    }
    let mut out = Vec::new();
    for (name, entry) in servers {
        let entry = entry
            .as_object()
            .ok_or_else(|| AppError::msg(format!("MCP '{name}' must be an object")))?;
        let url = entry
            .get("url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let command = entry
            .get("command")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let transport = entry
            .get("type")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let mut extra = BTreeMap::new();
        for (key, value) in entry {
            if JSON_KNOWN_KEYS.contains(&key.as_str()) || key == "_agentSync" {
                continue;
            }
            if key == "disabled" || key == "enabled" {
                continue;
            }
            extra.insert(key.clone(), value.clone());
        }
        out.push(ImportedMcpEntry {
            manifest: McpManifest {
                name: name.clone(),
                transport,
                command,
                args: json_string_array(entry.get("args"), &format!("MCP '{name}' args"))?,
                env: json_string_map(entry.get("env"), &format!("MCP '{name}' env"))?,
                url,
                headers: json_string_map(entry.get("headers"), &format!("MCP '{name}' headers"))?,
                auth_type: None,
                auth_hint: None,
                extra,
                extra_format: Some(mcp_fields::FORMAT_JSON.into()),
                ..Default::default()
            },
            disabled: json_disabled(entry),
        });
    }
    Ok(out)
}

/// Keys this tool understands in a JSON `mcpServers` entry.
const JSON_KNOWN_KEYS: &[&str] = &["type", "command", "args", "env", "url", "headers"];

fn json_disabled(entry: &serde_json::Map<String, Value>) -> bool {
    if let Some(disabled) = entry.get("disabled").and_then(|v| v.as_bool()) {
        return disabled;
    }
    entry
        .get("enabled")
        .and_then(|v| v.as_bool())
        .map(|enabled| !enabled)
        .unwrap_or(false)
}

/// Codex `~/.codex/config.toml`: `[mcp_servers.<name>]` tables.
///
/// Other top-level tables (`model`, `tui`, `projects` …) are left alone.
fn codex_toml_entries(raw: &str) -> AppResult<Vec<ImportedMcpEntry>> {
    let doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| AppError::msg(format!("Invalid Codex config.toml: {e}")))?;
    let Some(servers) = doc.get("mcp_servers").and_then(|item| item.as_table()) else {
        return Err(AppError::msg(
            "Codex config.toml must contain a [mcp_servers.*] table",
        ));
    };
    let mut out = Vec::new();
    for (name, item) in servers.iter() {
        let table = item
            .as_table()
            .ok_or_else(|| AppError::msg(format!("mcp_servers.{name} must be a table")))?;
        let url = table
            .get("url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let command = table
            .get("command")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let args = match table.get("args") {
            None => Vec::new(),
            Some(item) => item
                .as_array()
                .ok_or_else(|| AppError::msg(format!("mcp_servers.{name}.args must be an array")))?
                .iter()
                .map(|value| {
                    value.as_str().map(str::to_string).ok_or_else(|| {
                        AppError::msg(format!("mcp_servers.{name}.args must be strings"))
                    })
                })
                .collect::<AppResult<Vec<String>>>()?,
        };
        let env = toml_string_map(table, name, "env")?;
        let headers = toml_string_map(table, name, "http_headers")?;
        let auth_hint = table
            .get("bearer_token_env_var")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let disabled = table
            .get("enabled")
            .and_then(|v| v.as_bool())
            .map(|enabled| !enabled)
            .unwrap_or(false);
        let mut extra = BTreeMap::new();
        for (key, item) in table.iter() {
            if TOML_KNOWN_KEYS.contains(&key) || key == "enabled" {
                continue;
            }
            if let Some(value) = mcp_fields::toml_item_to_json(item) {
                extra.insert(key.to_string(), value);
            }
        }
        out.push(ImportedMcpEntry {
            manifest: McpManifest {
                name: name.to_string(),
                transport: Some(if url.is_some() { "http" } else { "stdio" }.into()),
                command,
                args,
                env,
                url,
                headers,
                auth_type: None,
                auth_hint,
                extra,
                extra_format: Some(mcp_fields::FORMAT_TOML.into()),
            },
            disabled,
        });
    }
    out.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
    Ok(out)
}

/// Keys this tool understands in a Codex `[mcp_servers.*]` table.
const TOML_KNOWN_KEYS: &[&str] = &["command", "args", "env", "url", "http_headers"];

fn toml_string_map(table: &Table, name: &str, key: &str) -> AppResult<HashMap<String, String>> {
    let Some(item) = table.get(key) else {
        return Ok(HashMap::new());
    };
    let inline = item.as_inline_table();
    if let Some(inline) = inline {
        let mut out = HashMap::new();
        for (k, v) in inline.iter() {
            let text = v.as_str().ok_or_else(|| {
                AppError::msg(format!("mcp_servers.{name}.{key}.{k} must be a string"))
            })?;
            out.insert(k.to_string(), text.to_string());
        }
        return Ok(out);
    }
    let Some(table) = item.as_table() else {
        return Err(AppError::msg(format!(
            "mcp_servers.{name}.{key} must be a table"
        )));
    };
    let mut out = HashMap::new();
    for (k, v) in table.iter() {
        let text = v.as_str().ok_or_else(|| {
            AppError::msg(format!("mcp_servers.{name}.{key}.{k} must be a string"))
        })?;
        out.insert(k.to_string(), text.to_string());
    }
    Ok(out)
}

fn json_string_array(value: Option<&Value>, label: &str) -> AppResult<Vec<String>> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| AppError::msg(format!("{label} must be an array")))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| AppError::msg(format!("{label} must be strings")))
        })
        .collect()
}

fn json_string_map(value: Option<&Value>, label: &str) -> AppResult<HashMap<String, String>> {
    let Some(value) = value else {
        return Ok(HashMap::new());
    };
    let obj = value
        .as_object()
        .ok_or_else(|| AppError::msg(format!("{label} must be an object")))?;
    let mut out = HashMap::new();
    for (key, item) in obj {
        let text = item
            .as_str()
            .ok_or_else(|| AppError::msg(format!("{label}.{key} must be a string")))?;
        out.insert(key.clone(), text.to_string());
    }
    Ok(out)
}

/// Create or replace an MCP manifest from structured fields.
pub fn save_mcp(manifest: &McpManifest, replace: bool) -> AppResult<PathBuf> {
    let repo = path_util::unified_repo_dir()?;
    save_mcp_to(&repo, manifest, replace)
}

pub fn prepare_mcp_manifest(manifest: &McpManifest) -> AppResult<McpManifest> {
    let name = sanitize_named(&manifest.name, "MCP name")?;
    let remote = manifest.is_remote();
    let has_command = manifest
        .command
        .as_ref()
        .map(|c| !c.trim().is_empty())
        .unwrap_or(false);
    if remote {
        let url = manifest.url.as_ref().map(|u| u.trim()).unwrap_or("");
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(AppError::msg("MCP url must start with http:// or https://"));
        }
        let transport = manifest.transport_kind();
        if transport != "http" && transport != "sse" {
            return Err(AppError::msg("Remote MCP transport must be http or sse"));
        }
    } else if !has_command {
        return Err(AppError::msg(
            "MCP command is required for stdio transport (or provide a url for HTTP/SSE)",
        ));
    }
    let mut out = manifest.clone();
    out.name = name;
    if remote {
        out.transport = Some(out.transport_kind().to_string());
        out.command = None;
        out.args.clear();
        out.env.clear();
        if let Some(url) = out.url.as_mut() {
            *url = url.trim().to_string();
        }
        normalize_bearer_auth(&mut out)?;
    } else {
        out.transport = Some("stdio".into());
        out.url = None;
        out.headers.clear();
    }
    Ok(out)
}

pub fn save_mcp_to(repo: &Path, manifest: &McpManifest, replace: bool) -> AppResult<PathBuf> {
    let prepared = prepare_mcp_manifest(manifest)?;
    let (catalog, _) = catalog::ensure(repo)?;
    if let Some(existing) = catalog
        .assets
        .iter()
        .find(|asset| asset.kind == AssetKind::Mcp && asset.name == prepared.name)
    {
        if !replace {
            return Err(AppError::msg(catalog::exists_message(
                AssetKind::Mcp,
                &prepared.name,
            )));
        }
        let dest = repo.join(&existing.path);
        write_mcp_file(&dest, &prepared)?;
        return Ok(dest);
    }
    let id = uuid::Uuid::new_v4().to_string();
    let rel = format!("mcp/{id}.json");
    let dest = repo.join(&rel);
    write_mcp_file(&dest, &prepared)?;
    catalog::insert(
        repo,
        CatalogEntry {
            id,
            kind: AssetKind::Mcp,
            name: prepared.name,
            path: rel,
        },
    )?;
    Ok(dest)
}

/// Rewrite one library MCP. Returns `(path, old display name, new display name)`.
pub fn rewrite_mcp_asset(
    repo: &Path,
    asset_id: &str,
    manifest: &McpManifest,
) -> AppResult<(PathBuf, String, String)> {
    let mut prepared = prepare_mcp_manifest(manifest)?;
    let catalog = catalog::load(repo)?;
    let entry = catalog
        .assets
        .iter()
        .find(|asset| asset.id == asset_id && asset.kind == AssetKind::Mcp)
        .ok_or_else(|| AppError::msg("MCP not found in library"))?;
    let old_name = entry.name.clone();
    if prepared.name != old_name
        && catalog
            .assets
            .iter()
            .any(|asset| asset.kind == AssetKind::Mcp && asset.name == prepared.name)
    {
        return Err(AppError::msg(catalog::exists_message(
            AssetKind::Mcp,
            &prepared.name,
        )));
    }
    let dest = repo.join(&entry.path);
    // Edit dialogs only submit the modeled fields; keep source-specific ones.
    if prepared.extra.is_empty() && prepared.extra_format.is_none() {
        if let Some(current) = fs::read_to_string(&dest)
            .ok()
            .and_then(|raw| serde_json::from_str::<McpManifest>(&raw).ok())
        {
            prepared.extra = current.extra;
            prepared.extra_format = current.extra_format;
        }
    }
    write_mcp_file(&dest, &prepared)?;
    if prepared.name != old_name {
        catalog::set_name(repo, asset_id, &prepared.name)?;
    }
    Ok((dest, old_name, prepared.name))
}

fn write_mcp_file(dest: &Path, manifest: &McpManifest) -> AppResult<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let pretty = serde_json::to_string_pretty(manifest)?;
    fs::write(dest, pretty)?;
    Ok(())
}

/// For `auth_type = bearer`, require a token and write canonical `Authorization: Bearer …`.
fn normalize_bearer_auth(manifest: &mut McpManifest) -> AppResult<()> {
    let auth = manifest
        .auth_type
        .as_deref()
        .unwrap_or("none")
        .trim()
        .to_ascii_lowercase();
    if auth != "bearer" {
        return Ok(());
    }

    let mut token: Option<String> = None;
    let mut drop_keys = Vec::new();
    for (key, value) in &manifest.headers {
        if key.eq_ignore_ascii_case("authorization") {
            token = Some(value.trim().to_string());
            drop_keys.push(key.clone());
        }
    }
    for key in drop_keys {
        manifest.headers.remove(&key);
    }

    let raw = token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| AppError::msg("Bearer token is required"))?;
    let token = if let Some(rest) = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
    {
        rest.trim().to_string()
    } else {
        raw
    };
    if token.is_empty() {
        return Err(AppError::msg("Bearer token is required"));
    }
    manifest
        .headers
        .insert("Authorization".into(), format!("Bearer {token}"));
    manifest.auth_type = Some("bearer".into());
    Ok(())
}

/// Create a markdown rule. The catalog id stays put; the filename is not the name.
pub fn save_rule(content: &str) -> AppResult<PathBuf> {
    let repo = path_util::unified_repo_dir()?;
    let name = format!("r-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    save_rule_to(&repo, &name, content, false)
}

pub fn save_rule_to(repo: &Path, name: &str, content: &str, replace: bool) -> AppResult<PathBuf> {
    let name = sanitize_named(name, "rule name")?;
    if content.trim().is_empty() {
        return Err(AppError::msg("Rule content is empty"));
    }
    let (catalog, _) = catalog::ensure(repo)?;
    if let Some(existing) = catalog
        .assets
        .iter()
        .find(|asset| asset.kind == AssetKind::Rule && asset.name == name)
    {
        if !replace {
            return Err(AppError::msg(catalog::exists_message(
                AssetKind::Rule,
                &name,
            )));
        }
        let dest = repo.join(&existing.path);
        replace_rule_file(&dest, content)?;
        return Ok(dest);
    }
    let id = uuid::Uuid::new_v4().to_string();
    let rel = format!("rules/{id}.md");
    let dest = repo.join(&rel);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&dest, content)?;
    catalog::insert(
        repo,
        CatalogEntry {
            id,
            kind: AssetKind::Rule,
            name,
            path: rel,
        },
    )?;
    Ok(dest)
}

pub fn read_skill_md(dir: &Path) -> AppResult<String> {
    let path = dir.join("SKILL.md");
    if !path.is_file() {
        return Err(AppError::msg("This skill has no SKILL.md."));
    }
    Ok(fs::read_to_string(path)?)
}

pub fn write_skill_md(dir: &Path, content: &str) -> AppResult<()> {
    if content.trim().is_empty() {
        return Err(AppError::msg("Skill content is empty"));
    }
    let path = dir.join("SKILL.md");
    if !path.is_file() {
        return Err(AppError::msg("This skill has no SKILL.md."));
    }
    fs::write(path, content)?;
    Ok(())
}

/// Overwrite an existing single-file rule. The filename stays so toggles keep the same id.
pub fn replace_rule_file(path: &Path, content: &str) -> AppResult<()> {
    if content.trim().is_empty() {
        return Err(AppError::msg("Rule content is empty"));
    }
    if path.is_dir() {
        return Err(AppError::msg(
            "This rule is a folder. Edit the markdown files inside it.",
        ));
    }
    if !path.is_file() {
        return Err(AppError::msg("Rule file not found"));
    }
    fs::write(path, content)?;
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> AppResult<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_rejects_path_chars() {
        assert!(sanitize_name("ok-skill_1").is_ok());
        assert!(sanitize_name("bad/name").is_err());
        assert!(sanitize_name("..").is_err());
    }

    #[test]
    fn import_skill_directory() {
        let staging = tempfile::tempdir().unwrap();
        let repo = staging.path();

        let src = staging.path().join("my-skill");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("SKILL.md"),
            "---\nname: my-skill\ndescription: Demo skill.\n---\n\n# My Skill",
        )
        .unwrap();
        fs::write(src.join("extra.txt"), "x").unwrap();

        let dest = import_skill_to(repo, &src, false).unwrap();
        assert!(dest.join("SKILL.md").exists());
        assert!(dest.join("extra.txt").exists());
        assert_ne!(dest, repo.join("skills").join("my-skill"));

        let err = import_skill_to(repo, &src, false).unwrap_err();
        assert!(err.to_string().contains("already exists"));

        fs::write(
            src.join("SKILL.md"),
            "---\nname: my-skill\ndescription: Updated.\n---\n\n# Updated",
        )
        .unwrap();
        let replaced = import_skill_to(repo, &src, true).unwrap();
        assert_eq!(replaced, dest);
        let body = fs::read_to_string(dest.join("SKILL.md")).unwrap();
        assert!(body.contains("Updated"));
    }

    #[test]
    fn standalone_markdown_is_rejected() {
        let staging = tempfile::tempdir().unwrap();
        let file = staging.path().join("notes.md");
        fs::write(&file, "---\nname: notes\ndescription: Notes.\n---\n").unwrap();

        let err = import_skill_to(staging.path(), &file, false).unwrap_err();
        assert!(err.to_string().contains("Standalone markdown"));
    }

    #[test]
    fn import_skill_md_copies_parent_folder() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("create-rule");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("SKILL.md"),
            "---\nname: create-rule\ndescription: Create a rule.\n---\n\n# Create Rule",
        )
        .unwrap();
        fs::write(src.join("helper.txt"), "h").unwrap();

        let dest = import_skill_to(staging.path(), &src.join("SKILL.md"), false).unwrap();
        assert!(dest.join("helper.txt").exists());
        let catalog = catalog::load(staging.path()).unwrap();
        assert!(catalog
            .assets
            .iter()
            .any(|asset| asset.name == "create-rule"));
    }

    #[test]
    fn skill_without_skill_md_is_rejected() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("empty-skill");
        fs::create_dir_all(&src).unwrap();

        let err = import_skill_to(staging.path(), &src, false).unwrap_err();
        assert!(err.to_string().contains("SKILL.md not found"));
    }

    #[test]
    fn skill_without_frontmatter_is_rejected() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("plain");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("SKILL.md"), "# plain\n").unwrap();

        let err = import_skill_to(staging.path(), &src, false).unwrap_err();
        assert!(err.to_string().contains("YAML frontmatter"));
    }

    #[test]
    fn skill_missing_required_fields_is_rejected() {
        let staging = tempfile::tempdir().unwrap();

        for (folder, body, expected) in [
            ("no-name", "---\ndescription: Demo.\n---\n", "name"),
            ("no-desc", "---\nname: no-desc\n---\n", "description"),
        ] {
            let src = staging.path().join(folder);
            fs::create_dir_all(&src).unwrap();
            fs::write(src.join("SKILL.md"), body).unwrap();
            let err = import_skill_to(staging.path(), &src, false).unwrap_err();
            assert!(
                err.to_string().contains(expected),
                "expected {expected} in {err}"
            );
        }
    }

    #[test]
    fn skill_invalid_name_is_rejected() {
        let staging = tempfile::tempdir().unwrap();

        for (folder, name) in [
            ("upper", "Bad Name"),
            ("double", "bad--name"),
            ("hyphen", "-bad"),
            ("symbol", "bad_name"),
        ] {
            let src = staging.path().join(folder);
            fs::create_dir_all(&src).unwrap();
            fs::write(
                src.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: Demo.\n---\n"),
            )
            .unwrap();
            let err = import_skill_to(staging.path(), &src, false).unwrap_err();
            assert!(err.to_string().contains("Invalid skill name"));
        }
    }

    #[test]
    fn skill_block_description_is_accepted() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("folded");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("SKILL.md"),
            "---\nname: folded\ndescription: >\n  line one\n  line two\n---\n",
        )
        .unwrap();

        import_skill_to(staging.path(), &src, false).unwrap();
    }

    #[test]
    fn skill_description_too_long_is_rejected() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("long-desc");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("SKILL.md"),
            format!(
                "---\nname: long-desc\ndescription: {}\n---\n",
                "a".repeat(1025)
            ),
        )
        .unwrap();

        let err = import_skill_to(staging.path(), &src, false).unwrap_err();
        assert!(err.to_string().contains("1-1024"));
    }

    #[test]
    fn skill_with_invalid_utf8_is_rejected() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("latin1");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("SKILL.md"), [0xff, 0xfe, 0xfd]).unwrap();

        let err = import_skill_to(staging.path(), &src, false).unwrap_err();
        assert!(err.to_string().contains("UTF-8"));
    }

    fn mcp_file(repo: &Path, name: &str) -> PathBuf {
        let catalog = catalog::load(repo).unwrap();
        let entry = catalog
            .assets
            .iter()
            .find(|asset| asset.kind == AssetKind::Mcp && asset.name == name)
            .unwrap_or_else(|| panic!("missing mcp {name}"));
        repo.join(&entry.path)
    }

    #[test]
    fn save_and_import_mcp_manifest() {
        let staging = tempfile::tempdir().unwrap();
        let repo = staging.path();

        let manifest = McpManifest {
            name: "demo".into(),
            transport: None,
            command: Some("npx".into()),
            args: vec!["-y".into(), "demo".into()],
            env: Default::default(),
            url: None,
            headers: Default::default(),
            auth_type: Some("none".into()),
            auth_hint: None,
            ..Default::default()
        };
        let dest = save_mcp_to(repo, &manifest, false).unwrap();
        assert_eq!(dest, mcp_file(repo, "demo"));
        assert!(dest.exists());
        let saved: McpManifest = serde_json::from_str(&fs::read_to_string(&dest).unwrap()).unwrap();
        assert_eq!(saved.transport.as_deref(), Some("stdio"));

        let err = save_mcp_to(repo, &manifest, false).unwrap_err();
        assert!(err.to_string().contains("already exists"));

        let other = staging.path().join("other.json");
        fs::write(
            &other,
            r#"{"mcpServers":{"demo":{"type":"stdio","command":"uvx","args":["pkg"]}}}"#,
        )
        .unwrap();
        import_mcp_to(repo, &other, true).unwrap();
        let raw = fs::read_to_string(dest).unwrap();
        assert!(raw.contains("uvx"));
        assert!(raw.contains("pkg"));
    }

    #[test]
    fn import_claude_mcp_servers_uses_keys_as_names() {
        let staging = tempfile::tempdir().unwrap();
        let source = staging.path().join("mcp.json");
        fs::write(
            &source,
            r#"{
              "mcpServers": {
                "playwright": {
                  "type": "stdio",
                  "command": "npx",
                  "args": ["-y", "@playwright/mcp@latest"],
                  "env": { "ROOT": "/tmp" }
                },
                "api-server": {
                  "type": "http",
                  "url": "https://api.example.com/mcp",
                  "headers": { "Authorization": "Bearer ${API_KEY}" }
                }
              },
              "projects": {
                "/tmp/demo": { "mcpServers": { "stripe": { "type": "http", "url": "https://mcp.stripe.com" } } }
              }
            }"#,
        )
        .unwrap();
        import_mcp_to(staging.path(), &source, false).unwrap();
        let repo = staging.path();
        assert!(mcp_file(repo, "playwright").is_file());
        assert!(mcp_file(repo, "api-server").is_file());
        let catalog = catalog::load(repo).unwrap();
        assert!(!catalog.assets.iter().any(|asset| asset.name == "stripe"));
        let api: McpManifest =
            serde_json::from_str(&fs::read_to_string(mcp_file(repo, "api-server")).unwrap())
                .unwrap();
        assert_eq!(api.name, "api-server");
        assert_eq!(api.transport.as_deref(), Some("http"));
        assert_eq!(api.url.as_deref(), Some("https://api.example.com/mcp"));
        assert_eq!(
            api.headers.get("Authorization").map(String::as_str),
            Some("Bearer ${API_KEY}")
        );
        let local: McpManifest =
            serde_json::from_str(&fs::read_to_string(mcp_file(repo, "playwright")).unwrap())
                .unwrap();
        assert_eq!(local.command.as_deref(), Some("npx"));
        assert_eq!(local.env.get("ROOT").map(String::as_str), Some("/tmp"));

        let err = import_mcp_to(repo, &source, false).unwrap_err();
        assert!(err.to_string().contains("already exists"));
        let before = fs::read_to_string(mcp_file(repo, "playwright")).unwrap();
        fs::write(
            &source,
            r#"{"mcpServers":{"playwright":{"command":"changed"},"fresh":{"command":"echo"}}}"#,
        )
        .unwrap();
        let err = import_mcp_to(repo, &source, false).unwrap_err();
        assert!(err.to_string().contains("playwright"));
        assert_eq!(
            fs::read_to_string(mcp_file(repo, "playwright")).unwrap(),
            before
        );
        let catalog = catalog::load(repo).unwrap();
        assert!(!catalog.assets.iter().any(|asset| asset.name == "fresh"));
    }

    #[test]
    fn import_codex_toml_reads_mcp_servers_tables() {
        let staging = tempfile::tempdir().unwrap();
        let repo = staging.path();
        let source = staging.path().join("config.toml");
        fs::write(
            &source,
            r#"model = "gpt-5.1-codex"

[mcp_servers.docs]
enabled = false
command = "docs-server"
args = ["--port", "4000"]
cwd = "/tmp/docs"
startup_timeout_sec = 20

[mcp_servers.github]
url = "https://github-mcp.example.com/mcp"
bearer_token_env_var = "GITHUB_TOKEN"
env_http_headers = { "X-Auth" = "AUTH_ENV" }
"#,
        )
        .unwrap();

        let imported = import_mcp_to(repo, &source, false).unwrap();
        assert_eq!(imported.len(), 2);
        assert!(imported.iter().any(|e| e.name == "docs" && e.disabled));
        assert!(imported.iter().any(|e| e.name == "github" && !e.disabled));

        let docs: McpManifest =
            serde_json::from_str(&fs::read_to_string(mcp_file(repo, "docs")).unwrap()).unwrap();
        assert_eq!(docs.transport.as_deref(), Some("stdio"));
        assert_eq!(docs.command.as_deref(), Some("docs-server"));
        assert_eq!(docs.args, vec!["--port".to_string(), "4000".to_string()]);
        assert_eq!(docs.extra_format.as_deref(), Some("toml"));
        assert_eq!(
            docs.extra.get("cwd").and_then(|v| v.as_str()),
            Some("/tmp/docs")
        );
        assert_eq!(
            docs.extra.get("startup_timeout_sec").and_then(|v| v.as_i64()),
            Some(20)
        );
        // `enabled` maps to the library switch, it is not stored as a field.
        assert!(docs.extra.get("enabled").is_none());

        let github: McpManifest =
            serde_json::from_str(&fs::read_to_string(mcp_file(repo, "github")).unwrap()).unwrap();
        assert_eq!(github.transport.as_deref(), Some("http"));
        assert_eq!(github.auth_hint.as_deref(), Some("GITHUB_TOKEN"));
        assert!(github.headers.is_empty());
        assert_eq!(
            github
                .extra
                .get("env_http_headers")
                .and_then(|v| v.get("X-Auth"))
                .and_then(|v| v.as_str()),
            Some("AUTH_ENV")
        );
        assert_eq!(
            github
                .extra
                .get("bearer_token_env_var")
                .and_then(|v| v.as_str()),
            Some("GITHUB_TOKEN")
        );
    }

    #[test]
    fn import_json_keeps_unmanaged_fields_and_disabled_flag() {
        let staging = tempfile::tempdir().unwrap();
        let repo = staging.path();
        let source = staging.path().join("mcp.json");
        fs::write(
            &source,
            r#"{
              "mcpServers": {
                "local-docs": {
                  "command": "npx",
                  "args": ["-y", "mcp-server"],
                  "envFile": ".env",
                  "disabled": true,
                  "_agentSync": true
                },
                "remote-api": {
                  "url": "http://localhost:3000/mcp",
                  "auth": { "CLIENT_ID": "cid", "scopes": ["read"] }
                }
              }
            }"#,
        )
        .unwrap();

        let imported = import_mcp_to(repo, &source, false).unwrap();
        assert!(imported.iter().any(|e| e.name == "local-docs" && e.disabled));
        assert!(imported.iter().any(|e| e.name == "remote-api" && !e.disabled));

        let local: McpManifest =
            serde_json::from_str(&fs::read_to_string(mcp_file(repo, "local-docs")).unwrap())
                .unwrap();
        assert_eq!(local.extra_format.as_deref(), Some("json"));
        assert_eq!(
            local.extra.get("envFile").and_then(|v| v.as_str()),
            Some(".env")
        );
        assert!(local.extra.get("disabled").is_none());
        assert!(local.extra.get("_agentSync").is_none());

        let remote: McpManifest =
            serde_json::from_str(&fs::read_to_string(mcp_file(repo, "remote-api")).unwrap())
                .unwrap();
        assert_eq!(
            remote
                .extra
                .get("auth")
                .and_then(|v| v.get("CLIENT_ID"))
                .and_then(|v| v.as_str()),
            Some("cid")
        );
    }

    #[test]
    fn save_remote_http_mcp_manifest() {
        let staging = tempfile::tempdir().unwrap();
        let repo = staging.path();
        let mut headers = std::collections::HashMap::new();
        headers.insert("Authorization".into(), "Bearer tok".into());

        let dest = save_mcp_to(
            repo,
            &McpManifest {
                name: "remote".into(),
                transport: Some("http".into()),
                command: None,
                args: vec![],
                env: Default::default(),
                url: Some("https://mcp.example.com/mcp".into()),
                headers,
                auth_type: Some("api_key".into()),
                auth_hint: None,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let saved: McpManifest = serde_json::from_str(&fs::read_to_string(dest).unwrap()).unwrap();
        assert_eq!(saved.transport.as_deref(), Some("http"));
        assert_eq!(saved.url.as_deref(), Some("https://mcp.example.com/mcp"));
        assert!(saved.command.is_none());
        assert_eq!(
            saved.headers.get("Authorization").map(String::as_str),
            Some("Bearer tok")
        );

        let err = save_mcp_to(
            repo,
            &McpManifest {
                name: "bad".into(),
                transport: Some("http".into()),
                command: None,
                args: vec![],
                env: Default::default(),
                url: Some("ftp://nope".into()),
                headers: Default::default(),
                auth_type: None,
                auth_hint: None,
                ..Default::default()
            },
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("http://"));
    }

    #[test]
    fn save_bearer_normalizes_authorization_header() {
        let staging = tempfile::tempdir().unwrap();
        let mut headers = std::collections::HashMap::new();
        headers.insert("authorization".into(), "tok-123".into());

        let dest = save_mcp_to(
            staging.path(),
            &McpManifest {
                name: "lazy".into(),
                transport: Some("http".into()),
                command: None,
                args: vec![],
                env: Default::default(),
                url: Some("https://example.com/mcp".into()),
                headers,
                auth_type: Some("bearer".into()),
                auth_hint: None,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let saved: McpManifest = serde_json::from_str(&fs::read_to_string(dest).unwrap()).unwrap();
        assert_eq!(saved.auth_type.as_deref(), Some("bearer"));
        assert_eq!(
            saved.headers.get("Authorization").map(String::as_str),
            Some("Bearer tok-123")
        );
    }

    #[test]
    fn save_rule_writes_markdown() {
        let staging = tempfile::tempdir().unwrap();
        let repo = staging.path();

        let dest = save_rule_to(repo, "agents-core", "# hello\n", false).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "# hello\n");
        assert_ne!(dest, repo.join("rules").join("agents-core.md"));

        let err = save_rule_to(repo, "agents-core", "# x", false).unwrap_err();
        assert!(err.to_string().contains("already exists"));

        let replaced = save_rule_to(repo, "agents-core", "# replaced\n", true).unwrap();
        assert_eq!(replaced, dest);
        assert_eq!(fs::read_to_string(replaced).unwrap(), "# replaced\n");
    }

    #[test]
    fn replace_rule_file_overwrites_same_path() {
        let staging = tempfile::tempdir().unwrap();
        let path = staging.path().join("r-abc.md");
        fs::write(&path, "old").unwrap();
        replace_rule_file(&path, "new body\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new body\n");
        assert!(replace_rule_file(&path, "   ").is_err());

        let dir = staging.path().join("folder-rule");
        fs::create_dir(&dir).unwrap();
        let err = replace_rule_file(&dir, "nope").unwrap_err();
        assert!(err.to_string().contains("folder"));
    }

    #[test]
    fn write_skill_md_replaces_existing_file() {
        let staging = tempfile::tempdir().unwrap();
        let dir = staging.path().join("skill");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "# old\n").unwrap();
        fs::write(dir.join("extra.txt"), "keep").unwrap();

        assert_eq!(read_skill_md(&dir).unwrap(), "# old\n");
        write_skill_md(&dir, "# new\n").unwrap();
        assert_eq!(fs::read_to_string(dir.join("SKILL.md")).unwrap(), "# new\n");
        assert_eq!(fs::read_to_string(dir.join("extra.txt")).unwrap(), "keep");
        assert!(write_skill_md(&dir, "  ").is_err());

        let empty = staging.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(read_skill_md(&empty)
            .unwrap_err()
            .to_string()
            .contains("SKILL.md"));
    }
}
