import type { AgentKind, AssetInfo, AssetToggle } from "./types";

/** Button label for the rules file this agent writes in the current scope. */
export function ruleViewLabel(
  kind: AgentKind,
  scope: "agent" | "project",
): string | null {
  if (kind === "cursor") return null;
  if (kind === "claude") return "View CLAUDE.md";
  if (kind === "codex") return scope === "project" ? "View AGENTS.md" : null;
  if (kind === "pi") {
    return scope === "project" ? "View APPEND_SYSTEM.md" : "View AGENTS.md";
  }
  return null;
}

/** Library drag order, then name for rules that have not been placed. */
export function orderAssets<T extends { id: string; name: string }>(
  items: T[],
  order?: string[] | null,
): T[] {
  const rank = new Map((order ?? []).map((id, index) => [id, index]));
  return items.slice().sort((a, b) => {
    const ia = rank.get(a.id);
    const ib = rank.get(b.id);
    if (ia != null && ib != null) return ia - ib;
    if (ia != null) return -1;
    if (ib != null) return 1;
    return a.name.localeCompare(b.name);
  });
}

/** Move `fromId` to the index currently occupied by `toId`. */
export function moveRule(
  ids: string[],
  fromId: string,
  toId: string,
): string[] | null {
  const from = ids.indexOf(fromId);
  const to = ids.indexOf(toId);
  if (from < 0 || to < 0 || from === to) return null;
  const next = ids.slice();
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

/** Merge enabled rule bodies in library order (name order when unset). */
export function assembleEnabledRules(
  assets: AssetInfo[],
  toggles: Record<string, AssetToggle>,
  order?: string[] | null,
): string {
  return orderAssets(
    assets.filter((a) => a.kind === "rule" && (toggles[a.id]?.enabled ?? false)),
    order,
  )
    .map((a) => (a.detail ?? "").trim())
    .filter((s) => s.length > 0)
    .join("\n\n");
}

export async function copyText(text: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text);
    return;
  }
  const el = document.createElement("textarea");
  el.value = text;
  el.setAttribute("readonly", "");
  el.style.position = "fixed";
  el.style.left = "-9999px";
  document.body.appendChild(el);
  el.select();
  const ok = document.execCommand("copy");
  document.body.removeChild(el);
  if (!ok) throw new Error("Clipboard copy failed");
}
