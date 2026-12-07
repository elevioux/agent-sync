import type { MessageKey } from "../i18n";
import type { AssetToggle } from "../types";

/**
 * Backend reason codes (`src-tauri/src/models.rs` → `status_code`) mapped to
 * UI copy. Keep both sides in sync when adding a code.
 */
const CODE_MESSAGES: Record<string, MessageKey> = {
  codex_no_rules_file: "statusCode.codexNoRulesFile",
  rules_file_user_owned: "statusCode.rulesFileUserOwned",
  skill_target_unmanaged: "statusCode.skillTargetUnmanaged",
  mcp_target_unmanaged: "statusCode.mcpTargetUnmanaged",
  mcp_auth_followup: "statusCode.mcpAuthFollowup",
  project_missing: "statusCode.projectMissing",
  wsl_mnt_slow: "statusCode.wslMntSlow",
};

export function hasStatusText(code?: string | null): boolean {
  return Boolean(code && code in CODE_MESSAGES);
}

/**
 * User-facing one-liner for a toggle: translated reason code first, then the
 * skipped/error fallback, then the raw backend message (technical detail).
 */
export function statusNote(
  toggle: AssetToggle | undefined,
  t: (key: MessageKey) => string,
): string | undefined {
  if (!toggle) return undefined;
  if (toggle.code && CODE_MESSAGES[toggle.code]) {
    return t(CODE_MESSAGES[toggle.code]);
  }
  if (toggle.status === "skipped") return t("status.skippedHint");
  if (toggle.status === "error") return toggle.message ?? undefined;
  return undefined;
}
