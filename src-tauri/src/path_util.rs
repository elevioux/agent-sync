use crate::error::{AppError, AppResult};
use crate::models::Runtime;
use std::fs;
use std::path::{Path, PathBuf};

/// Convert a Windows path to a WSL /mnt style path.
pub fn windows_to_wsl(path: &Path) -> AppResult<String> {
    let s = path
        .to_str()
        .ok_or_else(|| AppError::msg("Path contains invalid UTF-8"))?;
    let normalized = s.replace('\\', "/");
    if let Some(rest) = normalized
        .strip_prefix("//wsl$/")
        .or_else(|| normalized.strip_prefix("//wsl.localhost/"))
    {
        // \\wsl$\Distro\home\user -> /home/user (drop distro segment)
        let mut parts = rest.splitn(2, '/');
        let _distro = parts.next();
        let tail = parts.next().unwrap_or("");
        return Ok(format!("/{}", tail.trim_start_matches('/')));
    }
    if normalized.len() >= 2 && normalized.as_bytes()[1] == b':' {
        let drive = normalized.chars().next().unwrap().to_ascii_lowercase();
        let rest = normalized[2..].trim_start_matches('/');
        return Ok(format!("/mnt/{drive}/{rest}"));
    }
    if normalized.starts_with('/') {
        return Ok(normalized);
    }
    Err(AppError::msg(format!(
        "Cannot convert path to WSL form: {s}"
    )))
}

/// Path as seen by the given runtime when the host is Windows and repo lives on Windows.
pub fn path_for_runtime(path: &Path, runtime: &Runtime) -> AppResult<String> {
    match runtime {
        Runtime::Native => Ok(path.to_string_lossy().to_string()),
        Runtime::Wsl { .. } => windows_to_wsl(path),
    }
}

/// Windows-reachable path for a WSL target (drive letter, existing UNC, or `\\wsl$\distro\...`).
/// Used to read/write large files without stuffing payloads into `wsl.exe` argv.
pub fn wsl_windows_path(path: &Path, distro: &str) -> AppResult<PathBuf> {
    let s = path
        .to_str()
        .ok_or_else(|| AppError::msg("Path contains invalid UTF-8"))?;
    let normalized = s.replace('\\', "/");
    if normalized.starts_with("//wsl$/") || normalized.starts_with("//wsl.localhost/") {
        return Ok(path.to_path_buf());
    }
    // Host drive path is already Windows-reachable.
    if normalized.len() >= 2 && normalized.as_bytes()[1] == b':' {
        return Ok(path.to_path_buf());
    }
    let linux = if normalized.starts_with('/') {
        normalized
    } else {
        windows_to_wsl(path)?
    };
    Ok(PathBuf::from(format!(
        r"\\wsl$\{}\{}",
        distro,
        linux.trim_start_matches('/').replace('/', r"\")
    )))
}

/// Infer the project runtime from a path returned by the Windows folder picker.
/// WSL folders come back as `\\wsl$\<distro>\...` or `\\wsl.localhost\<distro>\...`.
pub fn parse_project_path(raw: &str) -> AppResult<(Runtime, String)> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::msg("Project path is empty"));
    }

    let normalized = raw.replace('\\', "/");
    let normalized = if let Some(rest) = normalized.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = normalized.strip_prefix("//?/") {
        rest.to_string()
    } else {
        normalized
    };

    if let Some(rest) = normalized
        .strip_prefix("//wsl$/")
        .or_else(|| normalized.strip_prefix("//wsl.localhost/"))
    {
        let mut parts = rest.splitn(2, '/');
        let distro = parts.next().unwrap_or("").trim();
        if distro.is_empty() {
            return Err(AppError::msg("WSL path is missing a distro name"));
        }
        let tail = parts.next().unwrap_or("");
        let linux = format!("/{}", tail.trim_start_matches('/'));
        return Ok((
            Runtime::Wsl {
                distro: distro.to_string(),
            },
            linux,
        ));
    }

    if cfg!(windows) && normalized.starts_with('/') && !normalized.starts_with("//") {
        return Err(AppError::msg(
            "A Linux path cannot identify the WSL distro. Select the folder through \\\\wsl$\\<distro>\\... instead.",
        ));
    }

    let native = if cfg!(windows) {
        normalized.replace('/', "\\")
    } else {
        normalized
    };
    Ok((Runtime::Native, native))
}

pub fn ensure_parent(path: &Path) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn home_dir() -> AppResult<PathBuf> {
    dirs::home_dir().ok_or_else(|| AppError::msg("Cannot resolve home directory"))
}

/// Fixed unified asset repo: `~/.agent-sync` (created with skills/rules/mcp if missing).
pub fn unified_repo_dir() -> AppResult<PathBuf> {
    let root = home_dir()?.join(".agent-sync");
    fs::create_dir_all(root.join("skills"))?;
    fs::create_dir_all(root.join("rules"))?;
    fs::create_dir_all(root.join("mcp"))?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn converts_drive_path() {
        let p = PathBuf::from(r"C:\Agents\repo\skills\foo");
        assert_eq!(windows_to_wsl(&p).unwrap(), "/mnt/c/Agents/repo/skills/foo");
    }

    #[test]
    fn converts_lowercase_drive_and_forward_slashes() {
        let p = PathBuf::from("d:/work/agent-sync");
        assert_eq!(windows_to_wsl(&p).unwrap(), "/mnt/d/work/agent-sync");
    }

    #[test]
    fn converts_wsl_unc_path() {
        let p = PathBuf::from(r"\\wsl$\Ubuntu\home\lin\.cursor");
        assert_eq!(windows_to_wsl(&p).unwrap(), "/home/lin/.cursor");
    }

    #[test]
    fn keeps_absolute_unix_path() {
        let p = PathBuf::from("/home/lin/project");
        assert_eq!(windows_to_wsl(&p).unwrap(), "/home/lin/project");
    }

    #[test]
    fn parses_native_and_network_paths() {
        let (runtime, path) = parse_project_path(r"C:\Projects\demo").unwrap();
        assert_eq!(runtime, Runtime::Native);
        assert_eq!(path, r"C:\Projects\demo");

        let (runtime, path) = parse_project_path(r"\\server\share\demo").unwrap();
        assert_eq!(runtime, Runtime::Native);
        assert_eq!(path, r"\\server\share\demo");
    }

    #[test]
    fn parses_wsl_unc_paths() {
        for raw in [
            r"\\wsl$\Ubuntu\home\lin\proj",
            r"\\wsl.localhost\Ubuntu\home\lin\proj",
            r"\\?\UNC\wsl.localhost\Ubuntu\home\lin\proj",
        ] {
            let (runtime, path) = parse_project_path(raw).unwrap();
            assert_eq!(
                runtime,
                Runtime::Wsl {
                    distro: "Ubuntu".into()
                }
            );
            assert_eq!(path, "/home/lin/proj");
        }
    }

    #[test]
    fn rejects_plain_linux_path_without_distro() {
        let err = parse_project_path("/home/lin/proj").unwrap_err();
        assert!(err.to_string().contains("cannot identify the WSL distro"));
    }

    #[test]
    fn rejects_relative_path() {
        let p = PathBuf::from(r"relative\path");
        assert!(windows_to_wsl(&p).is_err());
    }

    #[test]
    fn path_for_runtime_native_passthrough() {
        let p = PathBuf::from(r"C:\repo");
        let out = path_for_runtime(&p, &Runtime::Native).unwrap();
        assert!(out.contains("repo"));
    }

    #[test]
    fn path_for_runtime_wsl_translates() {
        let p = PathBuf::from(r"C:\repo\skills\a");
        let out = path_for_runtime(
            &p,
            &Runtime::Wsl {
                distro: "Ubuntu".into(),
            },
        )
        .unwrap();
        assert_eq!(out, "/mnt/c/repo/skills/a");
    }

    #[test]
    fn wsl_windows_path_keeps_unc_and_drive() {
        let unc = PathBuf::from(r"\\wsl$\Ubuntu-22.04\home\lin\.codex\config.toml");
        assert_eq!(wsl_windows_path(&unc, "Ubuntu-22.04").unwrap(), unc);
        let drive = PathBuf::from(r"C:\proj\.codex\config.toml");
        assert_eq!(wsl_windows_path(&drive, "Ubuntu").unwrap(), drive);
    }

    #[test]
    fn wsl_windows_path_builds_unc_from_linux() {
        let p = PathBuf::from("/home/lin/.codex/config.toml");
        assert_eq!(
            wsl_windows_path(&p, "Ubuntu-22.04").unwrap(),
            PathBuf::from(r"\\wsl$\Ubuntu-22.04\home\lin\.codex\config.toml")
        );
    }

    #[test]
    fn ensure_parent_creates_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a").join("b").join("c.txt");
        ensure_parent(&file).unwrap();
        assert!(file.parent().unwrap().exists());
    }

    #[test]
    fn unified_repo_dir_is_under_home_dot_agent_sync() {
        let root = unified_repo_dir().unwrap();
        assert_eq!(
            root.file_name().and_then(|s| s.to_str()),
            Some(".agent-sync")
        );
        assert!(root.join("skills").is_dir());
        assert!(root.join("rules").is_dir());
        assert!(root.join("mcp").is_dir());
        let home = home_dir().unwrap();
        assert_eq!(root, home.join(".agent-sync"));
    }
}
