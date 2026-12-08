use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Cursor,
    Claude,
    Codex,
    Pi,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Runtime {
    Native,
    Wsl { distro: String },
}

impl Default for Runtime {
    fn default() -> Self {
        Runtime::Native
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
    /// Locale-independent reason code; the UI renders it in the user's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// Stable reason codes attached to [`AssetToggle::code`].
///
/// Keep these values in sync with `src/i18n/messages.ts` (`statusCode.*`).
pub mod status_code {
    pub const CODEX_NO_RULES_FILE: &str = "codex_no_rules_file";
    pub const RULES_FILE_USER_OWNED: &str = "rules_file_user_owned";
    pub const SKILL_TARGET_UNMANAGED: &str = "skill_target_unmanaged";
    pub const MCP_TARGET_UNMANAGED: &str = "mcp_target_unmanaged";
    pub const MCP_AUTH_FOLLOWUP: &str = "mcp_auth_followup";
    pub const MCP_FIELDS_DROPPED: &str = "mcp_fields_dropped";
    pub const PROJECT_MISSING: &str = "project_missing";
    pub const WSL_MNT_SLOW: &str = "wsl_mnt_slow";
}

impl Default for AssetToggle {
    fn default() -> Self {
        Self {
            enabled: false,
            status: ApplyStatus::Off,
            message: None,
            code: None,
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
    /// Source-specific keys this tool does not model (`envFile`, `cwd`, …).
    /// Written back only to a target of the same [`Self::extra_format`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, Value>,
    /// `json` or `toml` — the format `extra` came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_format: Option<String>,
}

impl Default for McpManifest {
    fn default() -> Self {
        Self {
            name: String::new(),
            transport: None,
            command: None,
            args: Vec::new(),
            env: HashMap::new(),
            url: None,
            headers: HashMap::new(),
            auth_type: None,
            auth_hint: None,
            extra: BTreeMap::new(),
            extra_format: None,
        }
    }
}

impl McpManifest {
    pub fn is_remote(&self) -> bool {
        self.url
            .as_ref()
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn transport_kind(&self) -> &str {
        if let Some(t) = self
            .transport
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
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
    #[serde(default)]
    pub runtime: Runtime,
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
    fn project_without_runtime_defaults_to_native() {
        let project: ProjectTarget =
            serde_json::from_str(r#"{"id":"p1","path":"C:/work","name":"work"}"#).unwrap();
        assert_eq!(project.runtime, Runtime::Native);
        assert!(project.agents.is_empty());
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
