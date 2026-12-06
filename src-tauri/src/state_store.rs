use crate::error::{AppError, AppResult};
use crate::models::AppState;
use crate::path_util;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

pub struct StateStore {
    inner: Mutex<AppState>,
    path: PathBuf,
}

impl StateStore {
    pub fn load(app: &AppHandle) -> AppResult<Self> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::msg(e.to_string()))?;
        fs::create_dir_all(&dir)?;
        let path = dir.join("state.json");
        let mut state = if path.exists() {
            read_state_file(&path)?
        } else {
            AppState::default()
        };
        // Unified repo is always ~/.agent-sync — not user-selectable.
        let repo = path_util::unified_repo_dir()?;
        let (_catalog, legacy) = crate::catalog::ensure(&repo)?;
        crate::catalog::remap_state_ids(&mut state, &legacy);
        state.unified_repo = Some(repo.to_string_lossy().to_string());
        let raw = serde_json::to_string_pretty(&state)?;
        fs::write(&path, raw)?;
        if !legacy.is_empty() {
            crate::catalog::clear_legacy_ids(&repo)?;
        }
        Ok(Self {
            inner: Mutex::new(state),
            path,
        })
    }

    pub fn get(&self) -> AppResult<AppState> {
        Ok(self
            .inner
            .lock()
            .map_err(|_| AppError::msg("State lock poisoned"))?
            .clone())
    }

    pub fn repo_path(&self) -> AppResult<PathBuf> {
        let state = self.get()?;
        if let Some(repo) = state.unified_repo {
            return Ok(PathBuf::from(repo));
        }
        path_util::unified_repo_dir()
    }

    pub fn update<F, T>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut AppState) -> AppResult<T>,
    {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AppError::msg("State lock poisoned"))?;
        let result = f(&mut guard)?;
        // Keep unified repo pinned to the fixed home path.
        guard.unified_repo = Some(path_util::unified_repo_dir()?.to_string_lossy().to_string());
        let raw = serde_json::to_string_pretty(&*guard)?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.path, raw)?;
        Ok(result)
    }
}

/// Parse state without silently replacing a broken file with defaults.
fn read_state_file(path: &Path) -> AppResult<AppState> {
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|err| {
        AppError::msg(format!(
            "Cannot read {}: {err}. Fix or delete the file, then restart.",
            path.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_state_file_errors_and_is_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, "{not json").unwrap();

        let err = read_state_file(&path).unwrap_err().to_string();
        assert!(err.contains("Cannot read"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{not json");
    }

    #[test]
    fn valid_state_file_parses() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, r#"{"agents":[],"projects":[]}"#).unwrap();

        let state = read_state_file(&path).unwrap();
        assert!(state.agents.is_empty());
        assert!(state.is_library_enabled("skill:any"));
    }
}
