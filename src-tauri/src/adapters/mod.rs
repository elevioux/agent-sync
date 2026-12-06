mod claude;
mod codex;
mod cursor;
mod pi;

use crate::error::AppResult;
use crate::models::{AgentKind, AssetKind, Runtime};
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

    fn rule_target(
        &self,
        runtime: &Runtime,
        project: Option<&Path>,
        rule_name: &str,
        source_is_dir: bool,
    ) -> AppResult<PathBuf>;

    fn mcp_config_path(&self, runtime: &Runtime, project: Option<&Path>) -> AppResult<PathBuf>;

    fn mcp_format(&self) -> McpConfigFormat {
        McpConfigFormat::JsonMcpServers
    }

    fn destination_hint(
        &self,
        _kind: &AssetKind,
        runtime: &Runtime,
        project: Option<&Path>,
    ) -> String {
        let scope = if project.is_some() { "project" } else { "global" };
        format!(
            "{} · {} · {}",
            self.kind().label(),
            scope,
            runtime.label()
        )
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
    use std::path::PathBuf;

    #[test]
    fn cursor_project_skill_and_merged_rules_path() {
        let adapter = CursorAdapter;
        let project = PathBuf::from(r"C:\Projects\demo");
        let runtime = Runtime::Native;
        let skill = adapter
            .skill_target(&runtime, Some(&project), "hello-skill")
            .unwrap();
        assert_eq!(
            skill,
            project.join(".cursor").join("skills").join("hello-skill")
        );

        let rule_file = adapter
            .rule_target(&runtime, Some(&project), "any", false)
            .unwrap();
        assert_eq!(
            rule_file,
            project.join(".cursor").join("rules").join("AGENTS.mdc")
        );

        let mcp = adapter.mcp_config_path(&runtime, Some(&project)).unwrap();
        assert_eq!(mcp, project.join(".cursor").join("mcp.json"));
    }

    #[test]
    fn codex_mcp_uses_config_toml() {
        let adapter = CodexAdapter;
        let path = adapter
            .mcp_config_path(&Runtime::Native, None)
            .unwrap();
        assert!(path.ends_with(std::path::Path::new(".codex").join("config.toml")));
        assert_eq!(adapter.mcp_format(), McpConfigFormat::CodexToml);
    }

    #[test]
    fn claude_project_merged_claude_md_under_dot_claude() {
        let adapter = ClaudeAdapter;
        let project = PathBuf::from("/tmp/demo");
        let path = adapter
            .rule_target(&Runtime::Native, Some(&project), "any", false)
            .unwrap();
        assert_eq!(path, project.join(".claude").join("CLAUDE.md"));
    }

    #[test]
    fn pi_uses_agent_dir_and_project_dot_pi() {
        let adapter = PiAdapter;
        let project = PathBuf::from(r"C:\Projects\demo");
        let runtime = Runtime::Native;
        let skill = adapter
            .skill_target(&runtime, Some(&project), "pdf-tools")
            .unwrap();
        assert_eq!(skill, project.join(".pi").join("skills").join("pdf-tools"));
        let rule = adapter
            .rule_target(&runtime, Some(&project), "any", false)
            .unwrap();
        assert_eq!(rule, project.join(".pi").join("APPEND_SYSTEM.md"));
        let mcp = adapter.mcp_config_path(&runtime, Some(&project)).unwrap();
        assert_eq!(mcp, project.join(".pi").join("mcp.json"));
        assert_eq!(adapter.mcp_format(), McpConfigFormat::JsonMcpServers);
    }

    #[test]
    fn codex_project_rules_merge_into_codex_agents_md() {
        let adapter = CodexAdapter;
        let project = PathBuf::from("/tmp/demo");
        let path = adapter
            .rule_target(&Runtime::Native, Some(&project), "any-rule", false)
            .unwrap();
        assert_eq!(path, project.join(".codex").join("AGENTS.md"));
        let mcp = adapter
            .mcp_config_path(&Runtime::Native, Some(&project))
            .unwrap();
        assert_eq!(mcp, project.join(".codex").join("config.toml"));
    }
}

