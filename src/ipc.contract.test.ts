import { describe, expect, it } from "vitest";
import { assertSnakeCaseKeys, ipcArgs } from "./ipc";

describe("IPC arg contract", () => {
  it("keeps all invoke payload keys snake_case", () => {
    const samples = [
      ipcArgs.importSkill("C:/skills/foo", true),
      ipcArgs.importMcp("C:/mcp/a.json", false),
      ipcArgs.saveRule("# hi"),
      ipcArgs.updateRule("rule:r-test", "# updated"),
      ipcArgs.reorderRules(["rule:b", "rule:a"]),
      ipcArgs.addAgents([{ kind: "pi", runtime: { type: "native" } }]),
      ipcArgs.removeAgent("agent-1"),
      ipcArgs.saveMcp(
        {
          name: "demo",
          command: "npx",
          auth_type: "none",
        },
        true,
        "mcp-id",
      ),
      ipcArgs.saveMcp(
        {
          name: "remote",
          transport: "http",
          url: "https://mcp.example.com/mcp",
          headers: { authorization: "Bearer x" },
          auth_type: "bearer",
        },
        false,
      ),
      ipcArgs.getMcp("mcp:demo"),
      ipcArgs.getSkillMd("skill-1"),
      ipcArgs.updateSkillMd("skill-1", "# skill"),
      ipcArgs.setLibraryAssetEnabled("skill:x", true),
      ipcArgs.deleteLibraryAsset("rule:r1"),
      ipcArgs.addProject("C:/work/demo"),
      ipcArgs.toggleAsset({
        scope: "agent",
        target_id: "t1",
        asset_id: "skill:x",
        enabled: true,
      }),
      ipcArgs.toggleAsset({
        scope: "project",
        target_id: "p1",
        agent_kind: "pi",
        asset_id: "mcp:demo",
        enabled: true,
      }),
      ipcArgs.readMergedRule({
        scope: "agent",
        target_id: "a1",
      }),
      ipcArgs.listExternalAssets("agent", "a1"),
      ipcArgs.listExternalAssets("project", "p1", "codex"),
    ];

    for (const sample of samples) {
      expect(() => assertSnakeCaseKeys(sample)).not.toThrow();
    }
  });

  it("uses source_path not sourcePath", () => {
    const args = ipcArgs.importSkill("/tmp/x");
    expect(args).toHaveProperty("source_path");
    expect(args).not.toHaveProperty("sourcePath");
  });

  it("uses target_id not targetId", () => {
    const args = ipcArgs.toggleAsset({
      scope: "agent",
      target_id: "a1",
      asset_id: "skill:x",
      enabled: true,
    });
    expect(args.req).toHaveProperty("target_id");
    expect(args.req).not.toHaveProperty("targetId");
  });

  it("passes agent_kind for project toggles", () => {
    const args = ipcArgs.toggleAsset({
      scope: "project",
      target_id: "p1",
      agent_kind: "pi",
      asset_id: "mcp:demo",
      enabled: true,
    });
    expect(args.req.agent_kind).toBe("pi");
  });
});
