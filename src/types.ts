export type AgentKind = "cursor" | "claude" | "codex" | "pi";

export type Runtime =
  | { type: "native" }
  | { type: "wsl"; distro: string };

export type AssetKind = "skill" | "rule" | "mcp";
export type ApplyStatus = "on" | "off" | "skipped" | "error";

export interface AssetToggle {
  enabled: boolean;
  status: ApplyStatus;
  message?: string | null;
  /** Locale-independent reason code; see `statusCode.*` in messages. */
  code?: string | null;
}

export interface AssetInfo {
  id: string;
  name: string;
  kind: AssetKind;
  relative_path: string;
  auth_type?: string | null;
  detail?: string | null;
}

export interface McpManifest {
  name: string;
  transport?: string | null;
  command?: string | null;
  args?: string[];
  env?: Record<string, string>;
  url?: string | null;
  headers?: Record<string, string>;
  auth_type?: string | null;
  auth_hint?: string | null;
  /** Source-specific keys kept verbatim; only replayed to a same-format target. */
  extra?: Record<string, unknown>;
  extra_format?: string | null;
}

/** Agent-side asset not managed by Agent Sync (display only). */
export interface ExternalAsset {
  name: string;
  kind: AssetKind;
  path: string;
  detail?: string | null;
}

export interface AgentTarget {
  id: string;
  kind: AgentKind;
  runtime: Runtime;
  toggles: Record<string, AssetToggle>;
}

export interface ProjectAgentBinding {
  kind: AgentKind;
  toggles: Record<string, AssetToggle>;
}

export interface ProjectTarget {
  id: string;
  runtime: Runtime;
  path: string;
  name: string;
  agents: ProjectAgentBinding[];
}

export interface AppState {
  unified_repo?: string | null;
  agents: AgentTarget[];
  projects: ProjectTarget[];
  /** Global library master switch. Missing key means enabled. */
  library_enabled?: Record<string, boolean> | null;
  /** Library rule ids in merge order. Missing ids follow by name. */
  rule_order?: string[] | null;
}

export interface RuleFileView {
  path: string;
  content?: string | null;
}

export interface LibraryMutation {
  assets: AssetInfo[];
  state: AppState;
}

/** Library master switch: missing key defaults to enabled. */
export function isLibraryEnabled(state: AppState, assetId: string): boolean {
  const map = state.library_enabled;
  if (!map || !(assetId in map)) return true;
  return map[assetId] !== false;
}

export interface PlatformInfo {
  os: string;
  is_windows: boolean;
  wsl_available: boolean;
}

export const AGENT_LABELS: Record<AgentKind, string> = {
  cursor: "Cursor",
  claude: "Claude Code",
  codex: "Codex",
  pi: "Pi",
};

export function runtimeLabel(runtime: Runtime): string {
  if (runtime.type === "wsl") return `WSL · ${runtime.distro}`;
  return "Native";
}

export function runtimeKey(runtime: Runtime): string {
  return runtime.type === "wsl" ? `wsl:${runtime.distro}` : "native";
}

export function targetOptionKey(kind: AgentKind, runtime: Runtime): string {
  return `${kind}:${runtimeKey(runtime)}`;
}

export function parseTargetOptionKey(key: string): {
  kind: AgentKind;
  runtime: Runtime;
} {
  const [kind, runtimeType, distro] = key.split(":");
  if (
    kind !== "cursor" &&
    kind !== "claude" &&
    kind !== "codex" &&
    kind !== "pi"
  ) {
    throw new Error(`Invalid agent kind in target key: ${key}`);
  }
  if (runtimeType === "native") {
    return { kind, runtime: { type: "native" } };
  }
  if (runtimeType === "wsl" && distro) {
    return { kind, runtime: { type: "wsl", distro } };
  }
  throw new Error(`Invalid target key: ${key}`);
}

/** Flattened agent label for dropdowns, e.g. "Cursor (WSL)". */
export function agentTargetLabel(
  kind: AgentKind,
  runtime: Runtime,
  wslDistroCount = 1,
): string {
  const base = AGENT_LABELS[kind];
  if (runtime.type !== "wsl") return base;
  if (wslDistroCount > 1) return `${base} (WSL · ${runtime.distro})`;
  return `${base} (WSL)`;
}

export interface AgentRuntimeOption {
  key: string;
  label: string;
  kind: AgentKind;
  runtime: Runtime;
}

/** Supported agents × runtimes for a single dropdown. */
export function buildAgentRuntimeOptions(
  distros: string[],
  isWindows: boolean,
): AgentRuntimeOption[] {
  const kinds = Object.keys(AGENT_LABELS) as AgentKind[];
  const runtimes: Runtime[] = [{ type: "native" }];
  if (isWindows) {
    for (const distro of distros) {
      runtimes.push({ type: "wsl", distro });
    }
  }
  const wslCount = runtimes.filter((r) => r.type === "wsl").length;
  const out: AgentRuntimeOption[] = [];
  for (const kind of kinds) {
    for (const runtime of runtimes) {
      out.push({
        key: targetOptionKey(kind, runtime),
        label: agentTargetLabel(kind, runtime, wslCount),
        kind,
        runtime,
      });
    }
  }
  return out;
}

export const ASSET_TABS: AssetKind[] = ["skill", "mcp", "rule"];
