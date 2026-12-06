import { describe, expect, it } from "vitest";
import {
  agentTargetLabel,
  buildAgentRuntimeOptions,
  isLibraryEnabled,
  parseTargetOptionKey,
  runtimeLabel,
  targetOptionKey,
  type AppState,
} from "./types";

describe("runtimeLabel", () => {
  it("labels native runtime", () => {
    expect(runtimeLabel({ type: "native" })).toBe("Native");
  });

  it("labels wsl runtime with distro", () => {
    expect(runtimeLabel({ type: "wsl", distro: "Ubuntu" })).toBe("WSL · Ubuntu");
  });
});

describe("agentTargetLabel", () => {
  it("uses plain name for native", () => {
    expect(agentTargetLabel("cursor", { type: "native" })).toBe("Cursor");
  });

  it("flattens single WSL target", () => {
    expect(
      agentTargetLabel("codex", { type: "wsl", distro: "Ubuntu" }),
    ).toBe("Codex (WSL)");
  });

  it("includes distro when multiple WSL distros exist", () => {
    expect(
      agentTargetLabel("cursor", { type: "wsl", distro: "Debian" }, 2),
    ).toBe("Cursor (WSL · Debian)");
  });
});

describe("isLibraryEnabled", () => {
  it("defaults to enabled when key is missing", () => {
    const state: AppState = { agents: [], projects: [] };
    expect(isLibraryEnabled(state, "skill:x")).toBe(true);
  });

  it("reads global library master switch", () => {
    const state: AppState = {
      agents: [],
      projects: [],
      library_enabled: { "skill:x": false },
    };
    expect(isLibraryEnabled(state, "skill:x")).toBe(false);
    expect(isLibraryEnabled(state, "skill:y")).toBe(true);
  });
});

describe("buildAgentRuntimeOptions", () => {
  it("lists native-only options off Windows", () => {
    const opts = buildAgentRuntimeOptions(["Ubuntu"], false);
    expect(opts.map((o) => o.label)).toEqual([
      "Cursor",
      "Claude Code",
      "Codex",
      "Pi",
    ]);
  });

  it("crosses agents with WSL distros on Windows", () => {
    const opts = buildAgentRuntimeOptions(["Ubuntu"], true);
    expect(opts.map((o) => o.label)).toEqual([
      "Cursor",
      "Cursor (WSL)",
      "Claude Code",
      "Claude Code (WSL)",
      "Codex",
      "Codex (WSL)",
      "Pi",
      "Pi (WSL)",
    ]);
    expect(parseTargetOptionKey(opts[1].key)).toEqual({
      kind: "cursor",
      runtime: { type: "wsl", distro: "Ubuntu" },
    });
    expect(targetOptionKey("codex", { type: "native" })).toBe("codex:native");
  });
});
