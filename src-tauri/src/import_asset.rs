use crate::catalog::{self, CatalogEntry};
use crate::error::{AppError, AppResult};
use crate::models::{AssetKind, McpManifest};
use crate::path_util;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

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

/// Import a Claude `mcpServers` JSON file into the library.
pub fn import_mcp(source: &Path, replace: bool) -> AppResult<PathBuf> {
    let repo = path_util::unified_repo_dir()?;
    import_mcp_to(&repo, source, replace)
}

pub fn import_mcp_to(repo: &Path, source: &Path, replace: bool) -> AppResult<PathBuf> {
    if !source.is_file() {
        return Err(AppError::msg("Pick an MCP manifest .json file"));
    }
    let raw = fs::read_to_string(source)?;
    let manifests = claude_mcp_manifests(&raw)?;
    let mut names = HashSet::new();
    let (catalog, _) = catalog::ensure(repo)?;
    for manifest in &manifests {
        let name = sanitize_named(&manifest.name, "MCP name")?;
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
    let mut written = None;
    for manifest in &manifests {
        written = Some(save_mcp_to(repo, manifest, replace)?);
    }
    written.ok_or_else(|| AppError::msg("mcpServers is empty"))
}

/// Claude `.mcp.json` / user `mcpServers`: the object key is the server name.
fn claude_mcp_manifests(raw: &str) -> AppResult<Vec<McpManifest>> {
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
        out.push(McpManifest {
            name: name.clone(),
            transport,
            command,
            args: json_string_array(entry.get("args"), &format!("MCP '{name}' args"))?,
            env: json_string_map(entry.get("env"), &format!("MCP '{name}' env"))?,
            url,
            headers: json_string_map(entry.get("headers"), &format!("MCP '{name}' headers"))?,
            auth_type: None,
            auth_hint: None,
        });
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
    let prepared = prepare_mcp_manifest(manifest)?;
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
        fs::write(src.join("SKILL.md"), "# My Skill").unwrap();
        fs::write(src.join("extra.txt"), "x").unwrap();

        let dest = import_skill_to(repo, &src, false).unwrap();
        assert!(dest.join("SKILL.md").exists());
        assert!(dest.join("extra.txt").exists());
        assert_ne!(dest, repo.join("skills").join("my-skill"));

        let err = import_skill_to(repo, &src, false).unwrap_err();
        assert!(err.to_string().contains("already exists"));

        fs::write(src.join("SKILL.md"), "# Updated").unwrap();
        let replaced = import_skill_to(repo, &src, true).unwrap();
        assert_eq!(replaced, dest);
        let body = fs::read_to_string(dest.join("SKILL.md")).unwrap();
        assert!(body.contains("Updated"));
    }

    #[test]
    fn import_markdown_file_creates_named_folder() {
        let staging = tempfile::tempdir().unwrap();
        let file = staging.path().join("notes.md");
        fs::write(&file, "# Notes").unwrap();

        let dest = import_skill_to(staging.path(), &file, false).unwrap();
        assert!(dest.join("notes.md").exists());
        let catalog = catalog::load(staging.path()).unwrap();
        assert!(catalog
            .assets
            .iter()
            .any(|asset| asset.kind == AssetKind::Skill && asset.name == "notes"));
    }

    #[test]
    fn import_skill_md_copies_parent_folder() {
        let staging = tempfile::tempdir().unwrap();
        let src = staging.path().join("create-rule");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("SKILL.md"), "# Create Rule").unwrap();
        fs::write(src.join("helper.txt"), "h").unwrap();

        let dest = import_skill_to(staging.path(), &src.join("SKILL.md"), false).unwrap();
        assert!(dest.join("helper.txt").exists());
        let catalog = catalog::load(staging.path()).unwrap();
        assert!(catalog
            .assets
            .iter()
            .any(|asset| asset.name == "create-rule"));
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
