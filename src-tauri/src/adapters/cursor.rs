use super::{agent_home, AgentAdapter};
use crate::error::AppResult;
use crate::models::{AgentKind, Runtime};
use std::path::{Path, PathBuf};

pub struct CursorAdapter;

impl AgentAdapter for CursorAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Cursor
    }

    fn skill_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        skill_name: &str,
    ) -> AppResult<PathBuf> {
        let base = match project {
            Some(p) => p.join(".cursor").join("skills"),
            None => agent_home(runtime)?.join(".cursor").join("skills"),
        };
        Ok(base.join(skill_name))
    }

    fn rule_target(&self, home: &Path) -> AppResult<PathBuf> {
        // Enabled library rules are copied into Cursor User Rules, never written here.
        Ok(home.join(".cursor").join("rules").join("AGENTS.mdc"))
    }

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf> {
        Ok(match project {
            Some(p) => p.join(".cursor").join("mcp.json"),
            None => agent_home(runtime)?.join(".cursor").join("mcp.json"),
        })
    }
}
