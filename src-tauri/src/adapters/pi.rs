use super::{agent_home, AgentAdapter};
use crate::error::AppResult;
use crate::models::{AgentKind, Runtime};
use std::path::{Path, PathBuf};

pub struct PiAdapter;

impl AgentAdapter for PiAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Pi
    }

    fn skill_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        skill_name: &str,
    ) -> AppResult<PathBuf> {
        // https://docs.pi.dev/latest/skills
        let base = match project {
            Some(p) => p.join(".pi").join("skills"),
            None => agent_home(runtime)?
                .join(".pi")
                .join("agent")
                .join("skills"),
        };
        Ok(base.join(skill_name))
    }

    fn rule_target(&self, home: &Path) -> AppResult<PathBuf> {
        // Global user instructions live in the agent directory.
        Ok(home.join(".pi").join("agent").join("AGENTS.md"))
    }

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf> {
        // https://docs.pi.dev/latest/mcp
        Ok(match project {
            Some(p) => p.join(".pi").join("mcp.json"),
            None => agent_home(runtime)?
                .join(".pi")
                .join("agent")
                .join("mcp.json"),
        })
    }
}
