use crate::error::{AppError, AppResult};
use crate::models::Runtime;
#[cfg(windows)]
use crate::path_util::wsl_windows_path;
use crate::path_util::{ensure_parent, path_for_runtime};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkProbe {
    Missing,
    ManagedSymlink,
    Other,
}

/// Distro enumeration spawns `wsl.exe`, which can take seconds when the WSL
/// service is cold. Cache it for the process lifetime: nothing here needs to
/// observe a distro installed while the app is running.
static DISTRO_CACHE: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();

/// A cold `wsl.exe -l -q` has been measured at 6s; past this the service is not
/// answering and waiting longer only hides the problem.
const DISTRO_LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// Scripts can move real data (listings, writes), so allow more than a probe.
const WSL_EXEC_TIMEOUT: Duration = Duration::from_secs(60);

/// `Command::output()` has no timeout: a wedged WSL service blocks the calling
/// thread forever. Drain the pipes on their own threads (so a chatty child cannot
/// fill a pipe and deadlock) and give up on the deadline.
fn run_captured(mut command: Command, timeout: Duration) -> AppResult<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AppError::msg(format!("Failed to start process: {e}")))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| AppError::msg("No stdout pipe"))?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| AppError::msg("No stderr pipe"))?;
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    log::warn!(
                        target: "agent_sync::wsl",
                        "killed a process that exceeded {}s",
                        timeout.as_secs()
                    );
                    return Err(AppError::msg(format!(
                        "WSL did not answer within {}s; the WSL service may be stuck",
                        timeout.as_secs()
                    )));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(AppError::msg(format!("Failed to wait for process: {e}"))),
        }
    };

    Ok(Output {
        status,
        stdout: stdout_reader.join().unwrap_or_default(),
        stderr: stderr_reader.join().unwrap_or_default(),
    })
}

fn distro_cache() -> &'static Mutex<Option<Vec<String>>> {
    DISTRO_CACHE.get_or_init(|| Mutex::new(None))
}

pub fn list_wsl_distros() -> AppResult<Vec<String>> {
    if !cfg!(windows) {
        return Ok(vec![]);
    }
    if let Some(cached) = distro_cache()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
    {
        return Ok(cached);
    }
    let distros = query_wsl_distros()?;
    if let Ok(mut guard) = distro_cache().lock() {
        *guard = Some(distros.clone());
    }
    Ok(distros)
}

fn query_wsl_distros() -> AppResult<Vec<String>> {
    let started = std::time::Instant::now();
    let mut command = Command::new("wsl");
    command.args(["-l", "-q"]);
    let output = run_captured(command, DISTRO_LIST_TIMEOUT)
        .map_err(|e| AppError::msg(format!("Failed to run wsl: {e}")))?;
    let took = started.elapsed().as_millis();
    if took >= 1000 {
        log::warn!(target: "agent_sync::wsl", "wsl -l -q took {took}ms");
    } else {
        log::debug!(target: "agent_sync::wsl", "wsl -l -q took {took}ms");
    }
    if !output.status.success() {
        return Ok(vec![]);
    }
    // wsl -l often emits UTF-16LE
    let text = decode_wsl_list(&output.stdout);
    let distros = text
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}').to_string())
        .filter(|l| !l.is_empty())
        .filter(|l| !is_ignored_wsl_distro(l))
        .collect();
    Ok(distros)
}

fn is_ignored_wsl_distro(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "docker-desktop" || lower == "docker-desktop-data"
}

fn decode_wsl_list(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes.len() % 2 == 0 {
        let looks_utf16 = bytes.chunks(2).any(|c| c[1] == 0);
        if looks_utf16 {
            let u16s: Vec<u16> = bytes
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&u16s);
        }
    }
    String::from_utf8_lossy(bytes).to_string()
}

pub fn wsl_available() -> bool {
    list_wsl_distros().map(|d| !d.is_empty()).unwrap_or(false)
}

pub fn probe_link(path: &Path, runtime: &Runtime) -> AppResult<LinkProbe> {
    match runtime {
        Runtime::Native => probe_native(path),
        Runtime::Wsl { distro } => probe_wsl(distro, path),
    }
}

fn probe_native(path: &Path) -> AppResult<LinkProbe> {
    if !path.exists() && path.symlink_metadata().is_err() {
        return Ok(LinkProbe::Missing);
    }
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(_) => return Ok(LinkProbe::Missing),
    };
    if meta.file_type().is_symlink() {
        Ok(LinkProbe::ManagedSymlink)
    } else {
        Ok(LinkProbe::Other)
    }
}

fn probe_wsl(distro: &str, path: &Path) -> AppResult<LinkProbe> {
    let wsl_path = path_for_runtime(
        path,
        &Runtime::Wsl {
            distro: distro.to_string(),
        },
    )?;
    let script = format!(
        r#"p="{wsl_path}"; if [ ! -e "$p" ] && [ ! -L "$p" ]; then echo MISSING; elif [ -L "$p" ]; then echo SYMLINK; else echo OTHER; fi"#
    );
    let stdout = wsl_exec(distro, &script)?;
    Ok(match stdout.trim() {
        "MISSING" => LinkProbe::Missing,
        "SYMLINK" => LinkProbe::ManagedSymlink,
        _ => LinkProbe::Other,
    })
}

/// List directory entries as (name, is_dir). Missing directory → empty list.
pub fn list_entries(path: &Path, runtime: &Runtime) -> AppResult<Vec<(String, bool)>> {
    match runtime {
        Runtime::Native => {
            if !path.exists() {
                return Ok(vec![]);
            }
            let mut out = Vec::new();
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = entry.file_type()?.is_dir();
                out.push((name, is_dir));
            }
            Ok(out)
        }
        Runtime::Wsl { distro } => {
            let wsl_path = path_for_runtime(path, runtime)?;
            // find + -L/-d: include dangling symlinks; treat symlink-to-dir as directory.
            let script = format!(
                r#"p="{wsl_path}"; if [ ! -d "$p" ]; then exit 0; fi; find "$p" -mindepth 1 -maxdepth 1 \( -type d -o -type l -o -type f \) -print0 | while IFS= read -r -d '' f; do base=$(basename "$f"); if [ -d "$f" ]; then echo "D:$base"; else echo "F:$base"; fi; done"#
            );
            let stdout = wsl_exec(distro, &script).unwrap_or_default();
            let mut out = Vec::new();
            for line in stdout.lines() {
                let line = line.trim();
                if let Some(name) = line.strip_prefix("D:") {
                    if !name.is_empty() {
                        out.push((name.to_string(), true));
                    }
                } else if let Some(name) = line.strip_prefix("F:") {
                    if !name.is_empty() {
                        out.push((name.to_string(), false));
                    }
                }
            }
            Ok(out)
        }
    }
}

pub fn read_link_target(path: &Path, runtime: &Runtime) -> AppResult<Option<String>> {
    match runtime {
        Runtime::Native => {
            if !path
                .symlink_metadata()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return Ok(None);
            }
            Ok(Some(fs::read_link(path)?.to_string_lossy().to_string()))
        }
        Runtime::Wsl { distro } => {
            let wsl_path = path_for_runtime(path, runtime)?;
            let script = format!(
                r#"p="{wsl_path}"; if [ -L "$p" ]; then readlink -n "$p"; else echo '__NONE__'; fi"#
            );
            let out = wsl_exec(distro, &script)?;
            let trimmed = out.trim();
            if trimmed.is_empty() || trimmed == "__NONE__" {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
    }
}

/// Recursively copy a directory tree onto `target` (parent created as needed).
/// Existing `target` must be removed by the caller first when replacing.
pub fn copy_dir(source: &Path, target: &Path, runtime: &Runtime) -> AppResult<()> {
    match runtime {
        Runtime::Native => {
            ensure_parent(target)?;
            copy_dir_native(source, target)
        }
        Runtime::Wsl { distro } => {
            let src = path_for_runtime(source, runtime)?;
            let dst = path_for_runtime(target, runtime)?;
            let parent = Path::new(&dst)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| ".".into());
            let script = format!(r#"mkdir -p "{parent}" && cp -a "{src}" "{dst}""#);
            wsl_exec(distro, &script)?;
            Ok(())
        }
    }
}

/// Remove a file, symlink, or directory tree if it exists.
pub fn remove_path(path: &Path, runtime: &Runtime) -> AppResult<()> {
    match runtime {
        Runtime::Native => {
            if path
                .symlink_metadata()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                fs::remove_file(path).or_else(|_| fs::remove_dir(path))?;
                return Ok(());
            }
            if !path.exists() {
                return Ok(());
            }
            if path.is_dir() {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
            Ok(())
        }
        Runtime::Wsl { distro } => {
            let dst = path_for_runtime(path, runtime)?;
            let script =
                format!(r#"p="{dst}"; if [ -e "$p" ] || [ -L "$p" ]; then rm -rf "$p"; fi"#);
            wsl_exec(distro, &script)?;
            Ok(())
        }
    }
}

fn copy_dir_native(source: &Path, target: &Path) -> AppResult<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = target.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_native(&entry.path(), &to)?;
        } else if ty.is_symlink() {
            let link = fs::read_link(entry.path())?;
            #[cfg(windows)]
            {
                if fs::metadata(entry.path())
                    .map(|m| m.is_dir())
                    .unwrap_or(false)
                {
                    std::os::windows::fs::symlink_dir(&link, &to).map_err(map_symlink_err)?;
                } else {
                    std::os::windows::fs::symlink_file(&link, &to).map_err(map_symlink_err)?;
                }
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&link, &to)?;
            }
        } else {
            fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn map_symlink_err(err: std::io::Error) -> AppError {
    AppError::msg(format!(
        "Symlink failed ({err}). On Windows, enable Developer Mode or run as administrator."
    ))
}

pub fn write_text_file(path: &Path, contents: &str, runtime: &Runtime) -> AppResult<()> {
    match runtime {
        Runtime::Native => {
            ensure_parent(path)?;
            fs::write(path, contents)?;
            Ok(())
        }
        Runtime::Wsl { distro } => {
            // Large payloads (e.g. full Codex config.toml) exceed CreateProcess
            // argv limits when base64-embedded into `wsl.exe` (os error 206).
            // On Windows, write via \\wsl$\... / drive path instead.
            #[cfg(windows)]
            {
                let win_path = wsl_windows_path(path, distro)?;
                ensure_parent(&win_path)?;
                fs::write(&win_path, contents)?;
                return Ok(());
            }
            #[cfg(not(windows))]
            {
                let dst = path_for_runtime(path, runtime)?;
                let parent = Path::new(&dst)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| ".".into());
                let b64 = base64_encode(contents.as_bytes());
                let script = format!(r#"mkdir -p "{parent}" && echo {b64} | base64 -d > "{dst}""#);
                wsl_exec(distro, &script)?;
                Ok(())
            }
        }
    }
}

pub fn read_text_file(path: &Path, runtime: &Runtime) -> AppResult<Option<String>> {
    match runtime {
        Runtime::Native => {
            if !path.exists() {
                return Ok(None);
            }
            Ok(Some(fs::read_to_string(path)?))
        }
        Runtime::Wsl { distro } => {
            let dst = path_for_runtime(path, runtime)?;
            let script = format!(
                r#"if [ -f "{dst}" ]; then cat "{dst}"; else echo '__AGENT_SYNC_MISSING__'; fi"#
            );
            let out = wsl_exec(distro, &script)?;
            if out.trim() == "__AGENT_SYNC_MISSING__" {
                Ok(None)
            } else {
                Ok(Some(out))
            }
        }
    }
}

fn wsl_exec(distro: &str, script: &str) -> AppResult<String> {
    // wsl.exe may run the argv through an outer shell that expands `$vars` before
    // `bash -lc` sees them. Local vars like `$p` become empty and break probes/listing.
    // Pass the script via base64 so `$` never appears on that outer command line.
    let b64 = base64_encode(script.as_bytes());
    // printf avoids `echo` treating a leading `-` in base64 as flags.
    let wrapper = format!("printf '%s' '{b64}' | base64 -d | bash");
    let started = std::time::Instant::now();
    let mut command = Command::new("wsl");
    command.args(["-d", distro, "--", "bash", "-lc", &wrapper]);
    let output = run_captured(command, WSL_EXEC_TIMEOUT).map_err(|e| {
        log::error!(target: "agent_sync::wsl", "cannot run wsl -d {distro}: {e}");
        AppError::msg(format!("Failed to invoke WSL ({distro}): {e}"))
    })?;
    let took = started.elapsed().as_millis();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        log::warn!(
            target: "agent_sync::wsl",
            "wsl -d {distro} failed after {took}ms: {}",
            first_line(&stderr).unwrap_or("no stderr")
        );
        return Err(AppError::msg(format!(
            "WSL command failed in {distro}. Is the distro running? {stderr}{stdout}"
        )));
    }
    // WSL cold start is the usual suspect behind a stalled page, so a slow but
    // successful call still deserves a line users can point at.
    if took >= 1000 {
        log::warn!(target: "agent_sync::wsl", "wsl -d {distro} took {took}ms");
    } else {
        log::trace!(target: "agent_sync::wsl", "wsl -d {distro} took {took}ms");
    }
    Ok(stdout)
}

/// First non-empty line: WSL stderr can be a full traceback and the log line
/// only needs the gist (the command error keeps the whole text).
fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut buf = [0u8; 3];
        for (i, b) in chunk.iter().enumerate() {
            buf[i] = *b;
        }
        let n = chunk.len();
        let b0 = buf[0] as u32;
        let b1 = buf[1] as u32;
        let b2 = buf[2] as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 63) as usize] as char);
        out.push(TABLE[((triple >> 12) & 63) as usize] as char);
        if n > 1 {
            out.push(TABLE[((triple >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if n > 2 {
            out.push(TABLE[(triple & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Whether `path` is a directory as seen by `runtime`.
pub fn path_is_dir(path: &Path, runtime: &Runtime) -> AppResult<bool> {
    match runtime {
        Runtime::Native => Ok(path.is_dir()),
        Runtime::Wsl { distro } => {
            let wsl_path = path_for_runtime(path, runtime)?;
            let b64 = base64_encode(wsl_path.as_bytes());
            let script = format!(
                "p=$(printf '%s' '{b64}' | base64 -d); if [ -d \"$p\" ]; then echo 1; else echo 0; fi"
            );
            let out = wsl_exec(distro, &script)?;
            Ok(out.trim() == "1")
        }
    }
}

pub fn resolve_home(runtime: &Runtime) -> AppResult<PathBuf> {
    match runtime {
        Runtime::Native => crate::path_util::home_dir(),
        Runtime::Wsl { distro } => {
            let home = wsl_exec(distro, "echo -n $HOME")?.trim().to_string();
            // Represent as \\wsl$\distro\home\... for Windows-side PathBuf display/storage
            let unc = format!(
                r"\\wsl$\{}\{}",
                distro,
                home.trim_start_matches('/').replace('/', r"\")
            );
            Ok(PathBuf::from(unc))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Runtime;
    use std::fs;

    #[test]
    fn path_is_dir_native() {
        let dir = tempfile::tempdir().unwrap();
        assert!(path_is_dir(dir.path(), &Runtime::Native).unwrap());
        assert!(!path_is_dir(&dir.path().join("missing"), &Runtime::Native).unwrap());
    }

    #[test]
    fn path_is_dir_wsl() {
        if !cfg!(windows) || !wsl_available() {
            return;
        }
        let Some(distro) = list_wsl_distros().unwrap().into_iter().next() else {
            return;
        };
        let runtime = Runtime::Wsl {
            distro: distro.clone(),
        };
        assert!(path_is_dir(Path::new("/"), &runtime).unwrap());
        assert!(!path_is_dir(Path::new("/definitely-missing-agent-sync-dir"), &runtime).unwrap());
    }

    #[test]
    fn probe_missing_native() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nope");
        assert_eq!(
            probe_link(&path, &Runtime::Native).unwrap(),
            LinkProbe::Missing
        );
    }

    #[test]
    fn probe_other_for_real_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, "x").unwrap();
        assert_eq!(
            probe_link(&path, &Runtime::Native).unwrap(),
            LinkProbe::Other
        );
    }

    #[test]
    fn write_and_read_text_native() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("cfg.json");
        write_text_file(&path, "{\"a\":1}", &Runtime::Native).unwrap();
        let got = read_text_file(&path, &Runtime::Native).unwrap();
        assert_eq!(got.as_deref(), Some("{\"a\":1}"));
    }

    /// Windows CreateProcess command-line limit (chars). Embedding file bodies in
    /// `wsl.exe` argv hits this (os error 206) once config.toml grows.
    const CREATE_PROCESS_CMDLINE_LIMIT: usize = 32_767;

    fn legacy_wsl_write_wrapper(dst: &str, contents: &str) -> String {
        let parent = Path::new(dst)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".into());
        let b64 = base64_encode(contents.as_bytes());
        let script = format!(r#"mkdir -p "{parent}" && echo {b64} | base64 -d > "{dst}""#);
        let script_b64 = base64_encode(script.as_bytes());
        format!("printf '%s' '{script_b64}' | base64 -d | bash")
    }

    /// Sized like a real multi-MCP Codex `config.toml` (~20KB+); double-base64
    /// argv embedding crosses the CreateProcess limit (os error 206).
    fn large_codex_config_toml() -> String {
        let mut contents = String::from("model = \"gpt-5\"\n\n");
        for i in 0..60 {
            contents.push_str(&format!(
                "[mcp_servers.svc_{i}]\ncommand = \"npx\"\nargs = [\"-y\", \"mcp-server-{i}\", \"--token\", \"{}\"]\nenv = {{ API_KEY = \"{}\", HOME = \"/home/lin\" }}\n\n",
                "t".repeat(120),
                "k".repeat(120)
            ));
        }
        contents
    }

    #[test]
    fn legacy_wsl_argv_embed_exceeds_createprocess_limit_for_large_toml() {
        let contents = large_codex_config_toml();
        assert!(
            contents.len() > 20_000,
            "fixture should mirror real multi-MCP configs (got {} bytes)",
            contents.len()
        );
        let wrapper = legacy_wsl_write_wrapper("/home/lin/.codex/config.toml", &contents);
        assert!(
            wrapper.len() > CREATE_PROCESS_CMDLINE_LIMIT,
            "guard: large TOML must not be written via wsl argv (wrapper {} chars)",
            wrapper.len()
        );
    }

    #[cfg(windows)]
    #[test]
    fn wsl_runtime_write_text_file_handles_large_payload_without_wsl_argv() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".codex").join("config.toml");
        let contents = large_codex_config_toml();
        assert!(
            legacy_wsl_write_wrapper("/home/lin/.codex/config.toml", &contents).len()
                > CREATE_PROCESS_CMDLINE_LIMIT
        );
        // Drive-letter path + WSL runtime uses native fs::write (not wsl.exe argv).
        write_text_file(
            &path,
            &contents,
            &Runtime::Wsl {
                distro: "Ubuntu-22.04".into(),
            },
        )
        .expect("large WSL write must succeed via Windows path, not argv embed");
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    }

    #[test]
    fn copy_dir_and_remove_path_native() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("src");
        let target = dir.path().join("dst");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::write(source.join("a.txt"), "a").unwrap();
        fs::write(source.join("nested").join("b.txt"), "b").unwrap();
        copy_dir(&source, &target, &Runtime::Native).unwrap();
        assert_eq!(fs::read_to_string(target.join("a.txt")).unwrap(), "a");
        assert_eq!(
            fs::read_to_string(target.join("nested").join("b.txt")).unwrap(),
            "b"
        );
        remove_path(&target, &Runtime::Native).unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn wsl_script_base64_has_no_raw_dollar() {
        let script =
            r#"p="/home/lin/.codex/skills"; echo "$p"; for f in "$p"/*; do echo "$f"; done"#;
        let b64 = base64_encode(script.as_bytes());
        assert!(
            !b64.contains('$'),
            "wrapper payload must not reintroduce $ for outer shell"
        );
        let wrapper = format!("printf '%s' '{b64}' | base64 -d | bash");
        assert!(!wrapper.contains("$p"));
    }

    #[test]
    fn wsl_exec_preserves_shell_variables() {
        if !cfg!(windows) || !wsl_available() {
            return;
        }
        let distros = list_wsl_distros().unwrap();
        let Some(distro) = distros.into_iter().next() else {
            return;
        };
        let out = wsl_exec(
            &distro,
            r#"p="/home/lin/.codex/skills"; if [ -d "$p" ]; then echo OKDIR; find "$p" -mindepth 1 -maxdepth 1 -printf '%f\n' | head -n 5; else echo NODIR; fi"#,
        )
        .unwrap();
        assert!(
            out.contains("OKDIR"),
            "expected OKDIR from WSL list, got: {out}"
        );
    }

    #[test]
    fn wsl_list_entries_codex_skills() {
        if !cfg!(windows) || !wsl_available() {
            return;
        }
        let distros = list_wsl_distros().unwrap();
        let Some(distro) = distros.into_iter().find(|d| d.contains("Ubuntu")) else {
            return;
        };
        let runtime = Runtime::Wsl { distro };
        let home = match resolve_home(&runtime) {
            Ok(h) => h,
            Err(_) => return,
        };
        let skills = home.join(".codex").join("skills");
        let entries = list_entries(&skills, &runtime).unwrap();
        assert!(
            entries.iter().any(|(n, _)| n == "xlsx" || n == "coding"),
            "expected user Codex skills, got: {entries:?} under {skills:?}"
        );
    }

    #[test]
    fn decode_wsl_utf16_list() {
        // "Ubuntu\0\n" in UTF-16LE
        let bytes: Vec<u8> = "Ubuntu\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let text = decode_wsl_list(&bytes);
        assert!(text.contains("Ubuntu"));
    }

    #[test]
    fn ignores_docker_desktop_distros() {
        assert!(is_ignored_wsl_distro("docker-desktop"));
        assert!(is_ignored_wsl_distro("docker-desktop-data"));
        assert!(is_ignored_wsl_distro("Docker-Desktop"));
        assert!(!is_ignored_wsl_distro("Ubuntu"));
    }
}
