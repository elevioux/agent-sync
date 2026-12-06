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

    fn rule_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        _rule_name: &str,
        _source_is_dir: bool,
    ) -> AppResult<PathBuf> {
        // Enabled library rules merge into one AGENTS.mdc under .cursor/rules.
        let base = match project {
            Some(p) => p.join(".cursor").join("rules"),
            None => agent_home(runtime)?.join(".cursor").join("rules"),
        };
        Ok(base.join("AGENTS.mdc"))
    }

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf> {
        Ok(match project {
            Some(p) => p.join(".cursor").join("mcp.json"),
            None => agent_home(runtime)?.join(".cursor").join("mcp.json"),
        })
    }
}
