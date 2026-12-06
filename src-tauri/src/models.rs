use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Cursor,
    Claude,
    Codex,
    Pi,
}

impl AgentKind {
    pub const ALL: [AgentKind; 4] = [
        AgentKind::Cursor,
        AgentKind::Claude,
        AgentKind::Codex,
        AgentKind::Pi,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            AgentKind::Cursor => "cursor",
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
            AgentKind::Pi => "pi",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            AgentKind::Cursor => "Cursor",
            AgentKind::Claude => "Claude Code",
            AgentKind::Codex => "Codex",
            AgentKind::Pi => "Pi",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Runtime {
    Native,
    Wsl { distro: String },
}

impl Runtime {
    pub fn label(&self) -> String {
        match self {
            Runtime::Native => "Native".to_string(),
            Runtime::Wsl { distro } => format!("WSL · {distro}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Skill,
    Rule,
    Mcp,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApplyStatus {
    On,
    Off,
    Skipped,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetToggle {
    pub enabled: bool,
    pub status: ApplyStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Default for AssetToggle {
    fn default() -> Self {
        Self {
            enabled: false,
            status: ApplyStatus::Off,
            message: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetInfo {
    pub id: String,
    pub name: String,
    pub kind: AssetKind,
    pub relative_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// On-disk merged rules file for the current agent target.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleFileView {
    pub path: String,
    pub content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpManifest {
    pub name: String,
    /// `stdio` (default), `http`, or `sse`.
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Remote MCP endpoint (HTTP / SSE). When set, stdio fields are ignored on apply.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub auth_type: Option<String>,
    #[serde(default)]
    pub auth_hint: Option<String>,
}

impl McpManifest {
    pub fn is_remote(&self) -> bool {
        self.url
            .as_ref()
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn transport_kind(&self) -> &str {
        if let Some(t) = self.transport.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return t;
        }
        if self.is_remote() {
            "http"
        } else {
            "stdio"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTarget {
    pub id: String,
    pub kind: AgentKind,
    pub runtime: Runtime,
    #[serde(default)]
    pub toggles: HashMap<String, AssetToggle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectAgentBinding {
    pub kind: AgentKind,
    #[serde(default)]
    pub toggles: HashMap<String, AssetToggle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTarget {
    pub id: String,
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub agents: Vec<ProjectAgentBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppState {
    pub unified_repo: Option<String>,
    #[serde(default)]
    pub agents: Vec<AgentTarget>,
    #[serde(default)]
    pub projects: Vec<ProjectTarget>,
    /// Global library master switch per asset id. Missing key means enabled.
    #[serde(default)]
    pub library_enabled: HashMap<String, bool>,
    /// Library rule ids in merge order. Ids not listed follow, by name.
    #[serde(default)]
    pub rule_order: Vec<String>,
}

impl AppState {
    pub fn is_library_enabled(&self, asset_id: &str) -> bool {
        self.library_enabled.get(asset_id).copied().unwrap_or(true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformInfo {
    pub os: String,
    pub is_windows: bool,
    pub wsl_available: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_serde_roundtrip() {
        let native = Runtime::Native;
        let json = serde_json::to_string(&native).unwrap();
        assert_eq!(json, r#"{"type":"native"}"#);
        let back: Runtime = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Runtime::Native);

        let wsl = Runtime::Wsl {
            distro: "Ubuntu".into(),
        };
        let json = serde_json::to_string(&wsl).unwrap();
        let back: Runtime = serde_json::from_str(&json).unwrap();
        assert_eq!(back, wsl);
    }

    #[test]
    fn agent_kind_serde_snake_case() {
        let json = serde_json::to_string(&AgentKind::Claude).unwrap();
        assert_eq!(json, r#""claude""#);
        let back: AgentKind = serde_json::from_str(r#""cursor""#).unwrap();
        assert_eq!(back, AgentKind::Cursor);
    }

    #[test]
    fn app_state_default_deserializes_partial() {
        let state: AppState = serde_json::from_str("{}").unwrap();
        assert!(state.unified_repo.is_none());
        assert!(state.agents.is_empty());
        assert!(state.projects.is_empty());
        assert!(state.library_enabled.is_empty());
        assert!(state.rule_order.is_empty());
        assert!(state.is_library_enabled("skill:x"));
    }
}

