import { describe, expect, it } from "vitest";
import { assembleEnabledRules, moveRule, orderAssets, ruleViewLabel } from "./rules";
import type { AssetInfo, AssetToggle } from "./types";

describe("assembleEnabledRules", () => {
  const rules: AssetInfo[] = [
    {
      id: "rule:b",
      name: "b",
      kind: "rule",
      relative_path: "rules/b.md",
      detail: "Second rule",
    },
    {
      id: "rule:a",
      name: "a",
      kind: "rule",
      relative_path: "rules/a.md",
      detail: "First rule",
    },
    {
      id: "skill:x",
      name: "x",
      kind: "skill",
      relative_path: "skills/x",
    },
  ];

  it("joins enabled rule bodies in name order", () => {
    const toggles: Record<string, AssetToggle> = {
      "rule:a": { enabled: true, status: "on" },
      "rule:b": { enabled: true, status: "on" },
      "skill:x": { enabled: true, status: "on" },
    };
    expect(assembleEnabledRules(rules, toggles)).toBe(
      "First rule\n\nSecond rule",
    );
  });

  it("skips disabled and empty bodies", () => {
    const toggles: Record<string, AssetToggle> = {
      "rule:a": { enabled: false, status: "off" },
      "rule:b": { enabled: true, status: "on" },
    };
    expect(assembleEnabledRules(rules, toggles)).toBe("Second rule");
  });
});

describe("orderAssets", () => {
  const items = [
    { id: "rule:b", name: "b" },
    { id: "rule:a", name: "a" },
    { id: "rule:c", name: "c" },
  ];

  it("uses name order when nothing has been dragged", () => {
    expect(orderAssets(items, []).map((item) => item.name)).toEqual([
      "a",
      "b",
      "c",
    ]);
  });

  it("puts saved ids first and appends the rest by name", () => {
    expect(orderAssets(items, ["rule:c", "rule:a"]).map((item) => item.id)).toEqual([
      "rule:c",
      "rule:a",
      "rule:b",
    ]);
  });
});

describe("moveRule", () => {
  it("lands the dragged rule on the target index", () => {
    expect(moveRule(["a", "b", "c"], "a", "b")).toEqual(["b", "a", "c"]);
    expect(moveRule(["a", "b", "c"], "a", "c")).toEqual(["b", "c", "a"]);
    expect(moveRule(["a", "b", "c"], "c", "a")).toEqual(["c", "a", "b"]);
    expect(moveRule(["a", "b"], "a", "a")).toBeNull();
  });
});

describe("ruleViewLabel", () => {
  it("names the file each agent actually writes", () => {
    expect(ruleViewLabel("cursor", "agent")).toBeNull();
    expect(ruleViewLabel("cursor", "project")).toBeNull();
    expect(ruleViewLabel("claude", "agent")).toBe("View CLAUDE.md");
    expect(ruleViewLabel("claude", "project")).toBe("View CLAUDE.md");
    expect(ruleViewLabel("codex", "agent")).toBeNull();
    expect(ruleViewLabel("codex", "project")).toBe("View AGENTS.md");
    expect(ruleViewLabel("pi", "agent")).toBe("View AGENTS.md");
    expect(ruleViewLabel("pi", "project")).toBe("View APPEND_SYSTEM.md");
  });
});
