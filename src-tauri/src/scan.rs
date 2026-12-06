use crate::catalog::{self, CatalogEntry};
use crate::error::{AppError, AppResult};
use crate::models::{AssetInfo, AssetKind, McpManifest};
use std::fs;
use std::path::{Path, PathBuf};

pub fn scan_repo(repo: &Path) -> AppResult<Vec<AssetInfo>> {
    if !repo.exists() {
        return Err(AppError::msg(format!(
            "Unified repo not found: {}",
            repo.display()
        )));
    }
    let (catalog, _) = catalog::ensure(repo)?;
    let mut assets = Vec::new();
    for entry in catalog.assets {
        assets.push(asset_from_catalog(repo, &entry));
    }
    assets.sort_by(|a, b| {
        a.kind
            .as_order()
            .cmp(&b.kind.as_order())
            .then(a.name.cmp(&b.name))
    });
    Ok(assets)
}

fn asset_from_catalog(repo: &Path, entry: &CatalogEntry) -> AssetInfo {
    match entry.kind {
        AssetKind::Skill => AssetInfo {
            id: entry.id.clone(),
            name: entry.name.clone(),
            kind: AssetKind::Skill,
            relative_path: entry.path.clone(),
            auth_type: None,
            detail: None,
        },
        AssetKind::Rule => AssetInfo {
            id: entry.id.clone(),
            name: entry.name.clone(),
            kind: AssetKind::Rule,
            relative_path: entry.path.clone(),
            auth_type: None,
            detail: rule_body_preview(repo, &entry.path),
        },
        AssetKind::Mcp => {
            let (auth_type, detail) = match load_mcp_manifest(repo, &entry.path) {
                Ok(manifest) => {
                    let detail = if manifest.is_remote() {
                        manifest.url.clone()
                    } else {
                        manifest.command.clone().or(manifest.auth_hint.clone())
                    };
                    (manifest.auth_type, detail)
                }
                Err(_) => (None, None),
            };
            AssetInfo {
                id: entry.id.clone(),
                name: entry.name.clone(),
                kind: AssetKind::Mcp,
                relative_path: entry.path.clone(),
                auth_type,
                detail,
            }
        }
    }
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

/// Rule body for UI display (name is kept only as internal id).
fn rule_body_preview(repo: &Path, relative: &str) -> Option<String> {
    let source = repo.join(relative);
    let raw = if source.is_file() {
        fs::read_to_string(&source).ok()?
    } else if source.is_dir() {
        let mut parts = Vec::new();
        let mut entries: Vec<_> = fs::read_dir(&source).ok()?.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_file() && (name.ends_with(".md") || name.ends_with(".mdc")) {
                if let Ok(text) = fs::read_to_string(path) {
                    parts.push(text);
                }
            }
        }
        if parts.is_empty() {
            return None;
        }
        parts.join("\n\n")
    } else {
        return None;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn load_mcp_manifest(repo: &Path, relative: &str) -> AppResult<McpManifest> {
    let path = repo.join(relative);
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn asset_source_path(repo: &Path, relative: &str) -> PathBuf {
    repo.join(relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_repo(root: &Path) {
        fs::create_dir_all(root.join("skills/hello-skill")).unwrap();
        fs::write(root.join("skills/hello-skill/SKILL.md"), "# hi").unwrap();
        fs::create_dir_all(root.join("rules")).unwrap();
        fs::write(root.join("rules/agents-core.md"), "# rules").unwrap();
        fs::create_dir_all(root.join("rules/team")).unwrap();
        fs::create_dir_all(root.join("mcp")).unwrap();
        fs::write(
            root.join("mcp/demo.json"),
            r#"{
              "name": "demo",
              "command": "npx",
              "args": ["-y", "demo"],
              "auth_type": "none",
              "auth_hint": "n/a"
            }"#,
        )
        .unwrap();
    }

    #[test]
    fn scan_missing_repo_errors() {
        let err = scan_repo(Path::new("C:/definitely-missing-agent-sync-repo")).unwrap_err();
        assert!(err.to_string().contains("not found"));
    }

    #[test]
    fn scan_empty_repo_ok() {
        let dir = tempfile::tempdir().unwrap();
        let assets = scan_repo(dir.path()).unwrap();
        assert!(assets.is_empty());
    }

    #[test]
    fn scan_finds_skills_rules_mcp() {
        let dir = tempfile::tempdir().unwrap();
        write_repo(dir.path());
        let assets = scan_repo(dir.path()).unwrap();
        let skill = assets
            .iter()
            .find(|asset| asset.kind == AssetKind::Skill && asset.name == "hello-skill")
            .unwrap();
        let rule = assets
            .iter()
            .find(|asset| asset.kind == AssetKind::Rule && asset.name == "agents-core")
            .unwrap();
        let team = assets
            .iter()
            .find(|asset| asset.kind == AssetKind::Rule && asset.name == "team")
            .unwrap();
        let mcp = assets
            .iter()
            .find(|asset| asset.kind == AssetKind::Mcp && asset.name == "demo")
            .unwrap();
        assert!(!skill.id.contains(':'));
        assert_ne!(rule.id, team.id);
        assert_eq!(mcp.auth_type.as_deref(), Some("none"));
        assert_eq!(mcp.detail.as_deref(), Some("npx"));
        assert_eq!(rule.detail.as_deref(), Some("# rules"));
        assert!(!dir.path().join("skills/hello-skill").exists());
        assert!(dir
            .path()
            .join(&skill.relative_path)
            .join("SKILL.md")
            .is_file());

        let again = scan_repo(dir.path()).unwrap();
        let skill_again = again
            .iter()
            .find(|asset| asset.name == "hello-skill")
            .unwrap();
        assert_eq!(skill_again.id, skill.id);
    }

    #[test]
    fn load_mcp_manifest_reads_file() {
        let dir = tempfile::tempdir().unwrap();
        write_repo(dir.path());
        let m = load_mcp_manifest(dir.path(), "mcp/demo.json").unwrap();
        assert_eq!(m.name, "demo");
        assert_eq!(m.command.as_deref(), Some("npx"));
    }
}
