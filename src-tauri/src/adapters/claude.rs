use super::{agent_home, AgentAdapter};
use crate::error::AppResult;
use crate::models::{AgentKind, Runtime};
use std::path::{Path, PathBuf};

pub struct ClaudeAdapter;

impl AgentAdapter for ClaudeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Claude
    }

    fn skill_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        skill_name: &str,
    ) -> AppResult<PathBuf> {
        let base = match project {
            Some(p) => p.join(".claude").join("skills"),
            None => agent_home(runtime)?.join(".claude").join("skills"),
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
        // Enabled library rules merge into .claude/CLAUDE.md (not project-root CLAUDE.md).
        Ok(match project {
            Some(p) => p.join(".claude").join("CLAUDE.md"),
            None => agent_home(runtime)?.join(".claude").join("CLAUDE.md"),
        })
    }

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf> {
        Ok(match project {
            Some(p) => p.join(".mcp.json"),
            None => agent_home(runtime)?.join(".claude.json"),
        })
    }
}
