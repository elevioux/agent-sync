mod claude;
mod codex;
mod cursor;
mod pi;

use crate::error::AppResult;
use crate::models::{AgentKind, Runtime};
use crate::runtime;
use std::path::{Path, PathBuf};

pub use claude::ClaudeAdapter;
pub use codex::CodexAdapter;
pub use cursor::CursorAdapter;
pub use pi::PiAdapter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpConfigFormat {
    /// Cursor / Claude style JSON `{ "mcpServers": { ... } }`.
    JsonMcpServers,
    /// Codex `config.toml` `[mcp_servers.<name>]`.
    CodexToml,
}

pub trait AgentAdapter {
    fn kind(&self) -> AgentKind;

    fn skill_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        skill_name: &str,
    ) -> AppResult<PathBuf>;

    /// Agent-global merged rules file. Projects do not take rules.
    fn rule_target(&self, home: &Path) -> AppResult<PathBuf>;

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf>;

    fn mcp_format(&self) -> McpConfigFormat {
        McpConfigFormat::JsonMcpServers
    }
}

pub fn adapter_for(kind: &AgentKind) -> Box<dyn AgentAdapter> {
    match kind {
        AgentKind::Cursor => Box::new(CursorAdapter),
        AgentKind::Claude => Box::new(ClaudeAdapter),
        AgentKind::Codex => Box::new(CodexAdapter),
        AgentKind::Pi => Box::new(PiAdapter),
    }
}

pub fn agent_home(runtime: &Runtime) -> AppResult<PathBuf> {
    runtime::resolve_home(runtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Runtime;
    use std::path::{Path, PathBuf};

    #[test]
    fn cursor_project_skill_and_agent_home_rules() {
        let adapter = CursorAdapter;
        let project = PathBuf::from(r"C:\Projects\demo");
        let home = PathBuf::from(r"C:\Users\demo");
        let runtime = Runtime::Native;
        let skill = adapter
            .skill_target(&runtime, Some(&project), "hello-skill")
            .unwrap();
        assert_eq!(
            skill,
            project.join(".cursor").join("skills").join("hello-skill")
        );

        assert_eq!(
            adapter.rule_target(&home).unwrap(),
            home.join(".cursor").join("rules").join("AGENTS.mdc")
        );

        let mcp = adapter.mcp_config_path(&runtime, Some(&project)).unwrap();
        assert_eq!(mcp, project.join(".cursor").join("mcp.json"));
    }

    #[test]
    fn codex_mcp_uses_config_toml_and_has_no_rule_file() {
        let adapter = CodexAdapter;
        let path = adapter.mcp_config_path(&Runtime::Native, None).unwrap();
        assert!(path.ends_with(std::path::Path::new(".codex").join("config.toml")));
        assert_eq!(adapter.mcp_format(), McpConfigFormat::CodexToml);
        assert!(adapter.rule_target(Path::new("/tmp/home")).is_err());
    }

    #[test]
    fn claude_rule_target_lives_under_home() {
        let home = PathBuf::from("/tmp/home");
        assert_eq!(
            ClaudeAdapter.rule_target(&home).unwrap(),
            home.join(".claude").join("CLAUDE.md")
        );
    }

    #[test]
    fn pi_project_skills_and_mcp_plus_global_rules() {
        let adapter = PiAdapter;
        let project = PathBuf::from(r"C:\Projects\demo");
        let home = PathBuf::from(r"C:\Users\demo");
        let runtime = Runtime::Native;
        let skill = adapter
            .skill_target(&runtime, Some(&project), "pdf-tools")
            .unwrap();
        assert_eq!(skill, project.join(".pi").join("skills").join("pdf-tools"));
        assert_eq!(
            adapter.rule_target(&home).unwrap(),
            home.join(".pi").join("agent").join("AGENTS.md")
        );
        let mcp = adapter.mcp_config_path(&runtime, Some(&project)).unwrap();
        assert_eq!(mcp, project.join(".pi").join("mcp.json"));
        assert_eq!(adapter.mcp_format(), McpConfigFormat::JsonMcpServers);
    }
}
