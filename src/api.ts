import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { ipcArgs } from "./ipc";
import { describeError, log } from "./log";
import type {
  AgentKind,
  AppState,
  AssetInfo,
  ExternalAsset,
  LibraryMutation,
  McpManifest,
  PlatformInfo,
  RuleFileView,
  Runtime,
} from "./types";

/**
 * Frontend ↔ Rust IPC:
 * Commands use `#[tauri::command(rename_all = "snake_case")]`.
 * Always build args via `ipcArgs` (see ipc.contract.test.ts).
 *
 * Every call funnels through `invoke` below so the diagnostics log gets one line
 * per command with its duration. Arguments are never logged: they can carry skill
 * and MCP content.
 */

/** A call slower than this is the lead when a report says "the app froze". */
const SLOW_IPC_MS = 1000;

async function invoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  const started = performance.now();
  try {
    const value = await tauriInvoke<T>(command, args);
    const ms = Math.round(performance.now() - started);
    if (ms >= SLOW_IPC_MS) log.warn(`ipc ${command} slow: ${ms}ms`);
    else log.debug(`ipc ${command}: ${ms}ms`);
    return value;
  } catch (error) {
    const ms = Math.round(performance.now() - started);
    log.error(`ipc ${command} failed after ${ms}ms: ${describeError(error)}`);
    throw error;
  }
}

export const api = {
  getPlatform: () => invoke<PlatformInfo>("get_platform"),
  getLogDir: () => invoke<string | null>("get_log_dir"),
  listWslDistros: () => invoke<string[]>("list_wsl_distros"),
  getState: () => invoke<AppState>("get_state"),
  scanAssets: () => invoke<AssetInfo[]>("scan_assets"),
  importSkill: (source_path: string, replace = false) =>
    invoke<AssetInfo[]>("import_skill", ipcArgs.importSkill(source_path, replace)),
  importMcp: (source_path: string, replace = false) =>
    invoke<AssetInfo[]>("import_mcp", ipcArgs.importMcp(source_path, replace)),
  saveMcp: (manifest: McpManifest, replace = false, assetId: string | null = null) =>
    invoke<LibraryMutation>(
      "save_mcp",
      ipcArgs.saveMcp(manifest, replace, assetId),
    ),
  getMcp: (asset_id: string) =>
    invoke<McpManifest>("get_mcp", ipcArgs.getMcp(asset_id)),
  getSkillMd: (asset_id: string) =>
    invoke<string>("get_skill_md", ipcArgs.getSkillMd(asset_id)),
  updateSkillMd: (asset_id: string, content: string) =>
    invoke<LibraryMutation>(
      "update_skill_md",
      ipcArgs.updateSkillMd(asset_id, content),
    ),
  saveRule: (content: string) =>
    invoke<AssetInfo[]>("save_rule", ipcArgs.saveRule(content)),
  updateRule: (asset_id: string, content: string) =>
    invoke<LibraryMutation>("update_rule", ipcArgs.updateRule(asset_id, content)),
  reorderRules: (asset_ids: string[]) =>
    invoke<LibraryMutation>("reorder_rules", ipcArgs.reorderRules(asset_ids)),
  addProject: (path: string) =>
    invoke<AppState>("add_project", ipcArgs.addProject(path)),
  addAgents: (agents: { kind: AgentKind; runtime: Runtime }[]) =>
    invoke<AppState>("add_agents", ipcArgs.addAgents(agents)),
  removeAgent: (id: string) =>
    invoke<AppState>("remove_agent", ipcArgs.removeAgent(id)),
  removeProject: (id: string) =>
    invoke<AppState>("remove_project", ipcArgs.removeProject(id)),
  setLibraryAssetEnabled: (asset_id: string, enabled: boolean) =>
    invoke<AppState>(
      "set_library_asset_enabled",
      ipcArgs.setLibraryAssetEnabled(asset_id, enabled),
    ),
  deleteLibraryAsset: (asset_id: string) =>
    invoke<LibraryMutation>(
      "delete_library_asset",
      ipcArgs.deleteLibraryAsset(asset_id),
    ),
  toggleAsset: (req: {
    scope: "agent" | "project";
    target_id: string;
    asset_id: string;
    enabled: boolean;
    agent_kind?: AgentKind;
  }) => invoke<AppState>("toggle_asset", ipcArgs.toggleAsset(req)),
  readMergedRule: (req: { scope: "agent"; target_id: string }) =>
    invoke<RuleFileView>("read_merged_rule", ipcArgs.readMergedRule(req)),
  listExternalAssets: (
    scope: "agent" | "project",
    target_id: string,
    agent_kind?: AgentKind,
  ) =>
    invoke<ExternalAsset[]>(
      "list_external_assets",
      ipcArgs.listExternalAssets(scope, target_id, agent_kind),
    ),
};
