import type { AgentKind, Runtime } from "./types";

/**
 * Pure IPC argument builders.
 * Keep keys snake_case — commands use `rename_all = "snake_case"`.
 * Contract tests assert these shapes so camelCase regressions fail in CI, not in the UI.
 */
export const ipcArgs = {
  importSkill: (source_path: string, replace = false) => ({ source_path, replace }),
  importMcp: (source_path: string, replace = false) => ({ source_path, replace }),
  saveMcp: (
    manifest: {
      name: string;
      transport?: string | null;
      command?: string | null;
      args?: string[];
      env?: Record<string, string>;
      url?: string | null;
      headers?: Record<string, string>;
      auth_type?: string | null;
      auth_hint?: string | null;
    },
    replace = false,
    asset_id: string | null = null,
  ) => ({ manifest, replace, asset_id }),
  getMcp: (asset_id: string) => ({ asset_id }),
  getSkillMd: (asset_id: string) => ({ asset_id }),
  updateSkillMd: (asset_id: string, content: string) => ({ asset_id, content }),
  saveRule: (content: string) => ({ content }),
  updateRule: (asset_id: string, content: string) => ({ asset_id, content }),
  reorderRules: (asset_ids: string[]) => ({ asset_ids }),
  addProject: (path: string) => ({ path }),
  addAgents: (agents: { kind: AgentKind; runtime: Runtime }[]) => ({ agents }),
  removeAgent: (id: string) => ({ id }),
  removeProject: (id: string) => ({ id }),
  setLibraryAssetEnabled: (asset_id: string, enabled: boolean) => ({
    asset_id,
    enabled,
  }),
  deleteLibraryAsset: (asset_id: string) => ({ asset_id }),
  toggleAsset: (req: {
    scope: "agent" | "project";
    target_id: string;
    asset_id: string;
    enabled: boolean;
  }) => ({
    req: {
      scope: req.scope,
      target_id: req.target_id,
      asset_id: req.asset_id,
      enabled: req.enabled,
    },
  }),
  readMergedRule: (req: {
    scope: "agent" | "project";
    target_id: string;
    agent_kind?: AgentKind;
  }) => ({
    scope: req.scope,
    target_id: req.target_id,
    agent_kind: req.agent_kind ?? null,
  }),
  listExternalAssets: (
    scope: "agent" | "project",
    target_id: string,
    agent_kind?: AgentKind,
  ) => ({
    scope,
    target_id,
    agent_kind: agent_kind ?? null,
  }),
};

export function assertSnakeCaseKeys(value: unknown, path = "root"): void {
  if (Array.isArray(value)) {
    value.forEach((item, i) => assertSnakeCaseKeys(item, `${path}[${i}]`));
    return;
  }
  if (value && typeof value === "object") {
    for (const [key, child] of Object.entries(
      value as Record<string, unknown>,
    )) {
      if (!/^[a-z][a-z0-9_]*$/.test(key)) {
        throw new Error(`IPC key must be snake_case at ${path}: got "${key}"`);
      }
      assertSnakeCaseKeys(child, `${path}.${key}`);
    }
  }
}
