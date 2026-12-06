use super::{agent_home, AgentAdapter};
use crate::error::{AppError, AppResult};
use crate::models::{AgentKind, Runtime};
use std::path::{Path, PathBuf};

pub struct CodexAdapter;

impl AgentAdapter for CodexAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Codex
    }

    fn skill_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        skill_name: &str,
    ) -> AppResult<PathBuf> {
        let base = match project {
            Some(p) => p.join(".codex").join("skills"),
            None => agent_home(runtime)?.join(".codex").join("skills"),
        };
        Ok(base.join(skill_name))
    }

    fn rule_target(&self, _home: &Path) -> AppResult<PathBuf> {
        // Codex has no agent-global rules file; project rules are not supported.
        Err(AppError::msg("Codex has no global rules file."))
    }

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf> {
        // Codex MCP is declared in config.toml (`[mcp_servers.*]`), not a separate mcp.json.
        Ok(match project {
            Some(p) => p.join(".codex").join("config.toml"),
            None => agent_home(runtime)?.join(".codex").join("config.toml"),
        })
    }

    fn mcp_format(&self) -> super::McpConfigFormat {
        super::McpConfigFormat::CodexToml
    }
}
