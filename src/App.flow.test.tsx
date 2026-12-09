import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  AgentKind,
  AppState,
  AssetInfo,
  ProjectTarget,
  Runtime,
} from "./types";
import { buildAgentRuntimeOptions, runtimeKey } from "./types";

type ApiMock = {
  getPlatform: ReturnType<typeof vi.fn>;
  listWslDistros: ReturnType<typeof vi.fn>;
  getState: ReturnType<typeof vi.fn>;
  scanAssets: ReturnType<typeof vi.fn>;
  importSkill: ReturnType<typeof vi.fn>;
  importMcp: ReturnType<typeof vi.fn>;
  saveMcp: ReturnType<typeof vi.fn>;
  getMcp: ReturnType<typeof vi.fn>;
  saveRule: ReturnType<typeof vi.fn>;
  updateRule: ReturnType<typeof vi.fn>;
  getSkillMd: ReturnType<typeof vi.fn>;
  updateSkillMd: ReturnType<typeof vi.fn>;
  reorderRules: ReturnType<typeof vi.fn>;
  addAgents: ReturnType<typeof vi.fn>;
  addProject: ReturnType<typeof vi.fn>;
  removeAgent: ReturnType<typeof vi.fn>;
  removeProject: ReturnType<typeof vi.fn>;
  toggleAsset: ReturnType<typeof vi.fn>;
  listExternalAssets: ReturnType<typeof vi.fn>;
  readMergedRule: ReturnType<typeof vi.fn>;
  seedAssets: (next: AssetInfo[]) => void;
  seedAgents: (runtime?: Runtime) => void;
  seedAgentToggle: (
    kind: AgentKind,
    runtime: Runtime,
    assetId: string,
    enabled: boolean,
    code?: string,
  ) => void;
  seedProjects: (projects: ProjectTarget[]) => void;
  reset: () => void;
};

const openMock = vi.hoisted(() => vi.fn());

function ensureAgents(state: AppState, distros: string[] = ["Ubuntu"]) {
  const opts = buildAgentRuntimeOptions(distros, true);
  const next = opts.map((opt) => {
    const existing = state.agents.find(
      (a) =>
        a.kind === opt.kind &&
        ((opt.runtime.type === "native" && a.runtime.type === "native") ||
          (opt.runtime.type === "wsl" &&
            a.runtime.type === "wsl" &&
            a.runtime.distro === opt.runtime.distro)),
    );
    return (
      existing ?? {
        id: `agent-${opt.key}`,
        kind: opt.kind,
        runtime: opt.runtime,
        toggles: {},
      }
    );
  });
  state.agents = next;
}

const apiMock: ApiMock = vi.hoisted(() => {
  const state: AppState = {
    unified_repo: "C:\\Users\\lin\\.agent-sync",
    agents: [],
    projects: [],
  };
  let assets: AssetInfo[] = [];

  const api = {
    getPlatform: vi.fn(async () => ({
      os: "windows",
      is_windows: true,
    })),
    listWslDistros: vi.fn(async () => ["Ubuntu"]),
    getState: vi.fn(async () => structuredClone(state)),
    scanAssets: vi.fn(async () => structuredClone(assets)),
    importSkill: vi.fn(async (source_path: string) => {
      const name = source_path.replace(/\\/g, "/").split("/").filter(Boolean).pop()!;
      assets = [
        ...assets.filter((a) => a.id !== `skill:${name}`),
        {
          id: `skill:${name}`,
          name,
          kind: "skill",
          relative_path: `skills/${name}`,
        },
      ];
      return structuredClone(assets);
    }),
    importMcp: vi.fn(async () => structuredClone(assets)),
    saveMcp: vi.fn(
      async (manifest: {
        name: string;
        command?: string | null;
        url?: string | null;
        transport?: string | null;
        args?: string[];
        auth_type?: string | null;
        auth_hint?: string | null;
        headers?: Record<string, string>;
        env?: Record<string, string>;
      }) => {
        assets = [
          ...assets.filter((a) => a.id !== `mcp:${manifest.name}`),
          {
            id: `mcp:${manifest.name}`,
            name: manifest.name,
            kind: "mcp",
            relative_path: `mcp/${manifest.name}.json`,
            auth_type: manifest.auth_type ?? "none",
            detail: manifest.url ?? manifest.command ?? undefined,
          },
        ];
        return {
          assets: structuredClone(assets),
          state: structuredClone(state),
        };
      },
    ),
    getMcp: vi.fn(async (asset_id: string) => {
      const name = asset_id.replace(/^mcp:/, "");
      const existing = assets.find((a) => a.id === asset_id);
      return {
        name: existing?.name ?? name,
        transport: existing?.detail?.startsWith("http") ? "http" : "stdio",
        command: existing?.detail?.startsWith("http")
          ? null
          : (existing?.detail ?? "echo"),
        args: ["ok"],
        env: existing?.detail?.startsWith("http")
          ? {}
          : { API_KEY: "from-edit" },
        url: existing?.detail?.startsWith("http") ? existing.detail : null,
        headers: {},
        auth_type: existing?.auth_type ?? "none",
        auth_hint: "from library",
      };
    }),
    saveRule: vi.fn(async (content: string) => {
      const id = `r-test001`;
      assets = [
        ...assets.filter((a) => a.id !== `rule:${id}`),
        {
          id: `rule:${id}`,
          name: id,
          kind: "rule",
          relative_path: `rules/${id}.md`,
          detail: content.trim(),
        },
      ];
      return structuredClone(assets);
    }),
    getSkillMd: vi.fn(async () => "# Hello skill\n"),
    updateSkillMd: vi.fn(async () => ({
      assets: structuredClone(assets),
      state: structuredClone(state),
    })),
    updateRule: vi.fn(async (asset_id: string, content: string) => {
      assets = assets.map((a) =>
        a.id === asset_id ? { ...a, detail: content.trim() } : a,
      );
      return {
        assets: structuredClone(assets),
        state: structuredClone(state),
      };
    }),
    reorderRules: vi.fn(async (asset_ids: string[]) => {
      state.rule_order = asset_ids;
      return {
        assets: structuredClone(assets),
        state: structuredClone(state),
      };
    }),
    addAgents: vi.fn(
      async (agents: { kind: AppState["agents"][number]["kind"]; runtime: AppState["agents"][number]["runtime"] }[]) => {
        for (const agent of agents) {
          const key =
            agent.runtime.type === "wsl"
              ? `${agent.kind}:wsl:${agent.runtime.distro}`
              : `${agent.kind}:native`;
          if (state.agents.some((item) => item.id === `agent-${key}`)) continue;
          state.agents.push({
            id: `agent-${key}`,
            kind: agent.kind,
            runtime: agent.runtime,
            toggles: {},
          });
        }
        return structuredClone(state);
      },
    ),
    addProject: vi.fn(async () => structuredClone(state)),
    removeAgent: vi.fn(async (id: string) => {
      state.agents = state.agents.filter((agent) => agent.id !== id);
      return structuredClone(state);
    }),
    removeProject: vi.fn(async () => structuredClone(state)),
    toggleAsset: vi.fn(
      async (req: {
        scope: "agent" | "project";
        target_id: string;
        asset_id: string;
        enabled: boolean;
        agent_kind?: AgentKind;
      }) => {
        if (req.scope === "agent") {
          const agent = state.agents.find((item) => item.id === req.target_id);
          if (agent) {
            agent.toggles[req.asset_id] = {
              enabled: req.enabled,
              status: req.enabled ? "on" : "off",
              message: null,
            };
          }
        } else if (req.scope === "project" && req.agent_kind) {
          const project = state.projects.find(
            (item) => item.id === req.target_id,
          );
          if (project) {
            let binding = project.agents.find(
              (item) => item.kind === req.agent_kind,
            );
            if (!binding) {
              binding = { kind: req.agent_kind, toggles: {} };
              project.agents.push(binding);
            }
            binding.toggles[req.asset_id] = {
              enabled: req.enabled,
              status: req.enabled ? "on" : "off",
              message: null,
            };
          }
        }
        return structuredClone(state);
      },
    ),
    listExternalAssets: vi.fn(async () => []),
    readMergedRule: vi.fn(async () => ({
      path: "C:\\Users\\lin\\.cursor\\rules\\AGENTS.mdc",
      content: "---\nagentSync: true\n---\n\nPrefer simple code\n",
    })),
    seedAssets: (next: AssetInfo[]) => {
      assets = structuredClone(next);
    },
    seedAgents: (runtime?: Runtime) => {
      ensureAgents(state);
      if (runtime) {
        state.agents = state.agents.filter(
          (agent) => runtimeKey(agent.runtime) === runtimeKey(runtime),
        );
      }
    },
    seedAgentToggle: (
      kind: AgentKind,
      runtime: Runtime,
      assetId: string,
      enabled: boolean,
      code?: string,
    ) => {
      const agent = state.agents.find(
        (item) =>
          item.kind === kind && runtimeKey(item.runtime) === runtimeKey(runtime),
      );
      if (agent) {
        agent.toggles[assetId] = {
          enabled,
          status: code ? "skipped" : enabled ? "on" : "off",
          message: code ? "Target already exists without Agent Sync marker" : null,
          code: code ?? null,
        };
      }
    },
    seedProjects: (projects: ProjectTarget[]) => {
      state.projects = structuredClone(projects);
    },
    reset: () => {
      state.agents = [];
      state.projects = [];
      state.rule_order = undefined;
      assets = [];
      api.getPlatform.mockClear();
      api.listWslDistros.mockClear();
      api.getState.mockClear();
      api.scanAssets.mockClear();
      api.importSkill.mockClear();
      api.importMcp.mockClear();
      api.saveMcp.mockClear();
      api.getMcp.mockClear();
      api.saveRule.mockClear();
      api.updateRule.mockClear();
      api.getSkillMd.mockClear();
      api.updateSkillMd.mockClear();
      api.reorderRules.mockClear();
      api.addAgents.mockClear();
      api.addProject.mockClear();
      api.removeAgent.mockClear();
      api.removeProject.mockClear();
      api.toggleAsset.mockClear();
      api.listExternalAssets.mockClear();
      api.readMergedRule.mockClear();
    },
  };
  return api;
}) as unknown as ApiMock;

vi.mock("./api", () => ({ api: apiMock }));
const confirmMock = vi.hoisted(() => vi.fn(async () => false));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (...args: unknown[]) => openMock(...args),
  confirm: (...args: unknown[]) => confirmMock(...args),
}));

import App from "./App";

describe("App user flows (component)", () => {
  beforeEach(() => {
    apiMock.reset();
    openMock.mockReset();
    confirmMock.mockReset();
    confirmMock.mockResolvedValue(false);
  });

  it("boots Library with fixed repo and empty assets", async () => {
    render(<App />);
    expect(
      await screen.findByRole("heading", { name: "Library" }),
    ).toBeInTheDocument();
    expect(screen.getByText("C:\\Users\\lin\\.agent-sync")).toBeInTheDocument();
    expect(screen.getByText(/No skills yet/i)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Import skills" }),
    ).toBeInTheDocument();
  });

  it("does not enumerate WSL distros on boot", async () => {
    // A cold `wsl.exe` used to run during the first render and froze input for
    // seconds, so enumeration must wait for an explicit "add agent" click.
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    expect(apiMock.listWslDistros).not.toHaveBeenCalled();
  });

  it("Import skill uses dialog path and shows the skill", async () => {
    const user = userEvent.setup();
    openMock.mockResolvedValue("C:\\skills\\hello-skill");
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Import skills" }));

    await waitFor(() => {
      expect(openMock).toHaveBeenCalled();
      expect(apiMock.importSkill).toHaveBeenCalledWith(
        "C:\\skills\\hello-skill",
        false,
      );
    });

    expect((await screen.findAllByText("hello-skill")).length).toBeGreaterThan(0);
    expect(await screen.findByText(/Added 1/)).toBeInTheDocument();
  });

  it("imports multiple skill folders and summarizes the result", async () => {
    const user = userEvent.setup();
    openMock.mockResolvedValue(["C:\\skills\\one", "C:\\skills\\two"]);
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Import skills" }));

    await waitFor(() => {
      expect(apiMock.importSkill).toHaveBeenCalledTimes(2);
    });
    expect(apiMock.importSkill).toHaveBeenNthCalledWith(
      1,
      "C:\\skills\\one",
      false,
    );
    expect(apiMock.importSkill).toHaveBeenNthCalledWith(
      2,
      "C:\\skills\\two",
      false,
    );
    expect(await screen.findByText(/Added 2/)).toBeInTheDocument();
  });

  it("asks before replacing a conflicting skill in a batch", async () => {
    const user = userEvent.setup();
    openMock.mockResolvedValue("C:\\skills\\one");
    apiMock.importSkill.mockRejectedValueOnce(
      "Skill 'one' already exists in the library.",
    );
    confirmMock.mockResolvedValueOnce(true);
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Import skills" }));

    await waitFor(() => {
      expect(apiMock.importSkill).toHaveBeenCalledTimes(2);
    });
    expect(apiMock.importSkill).toHaveBeenLastCalledWith(
      "C:\\skills\\one",
      true,
    );
    expect(await screen.findByText(/Added 1/)).toBeInTheDocument();
  });

  it("skips a conflicting skill when replace is declined", async () => {
    const user = userEvent.setup();
    openMock.mockResolvedValue(["C:\\skills\\one", "C:\\skills\\two"]);
    apiMock.importSkill.mockRejectedValueOnce(
      "Skill 'one' already exists in the library.",
    );
    confirmMock.mockResolvedValueOnce(false);
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Import skills" }));

    await waitFor(() => {
      expect(apiMock.importSkill).toHaveBeenCalledTimes(2);
    });
    expect(await screen.findByText(/Skipped 1/)).toBeInTheDocument();
  });

  it("reports an invalid skill and keeps importing the rest", async () => {
    const user = userEvent.setup();
    openMock.mockResolvedValue(["C:\\skills\\bad", "C:\\skills\\good"]);
    apiMock.importSkill.mockRejectedValueOnce(
      "SKILL.md not found in C:\\skills\\bad",
    );
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Import skills" }));

    await waitFor(() => {
      expect(apiMock.importSkill).toHaveBeenCalledTimes(2);
    });
    expect(await screen.findByText(/Failed 1/)).toBeInTheDocument();
    expect(screen.getByText(/SKILL.md not found/)).toBeInTheDocument();
  });

  it("does nothing when the skill picker is cancelled", async () => {
    const user = userEvent.setup();
    openMock.mockResolvedValue(null);
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Import skills" }));

    await waitFor(() => {
      expect(openMock).toHaveBeenCalled();
    });
    expect(apiMock.importSkill).not.toHaveBeenCalled();
  });

  it("Add MCP form saves and lists the MCP", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("tab", { name: "MCP" }));
    await user.click(screen.getByRole("button", { name: "Add MCP" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).queryByPlaceholderText("https://mcp.example.com/mcp"),
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByRole("radio", { name: "Bearer token" }),
    ).not.toBeInTheDocument();
    await user.type(within(dialog).getByPlaceholderText("context7"), "demo-mcp");
    const command = within(dialog).getByPlaceholderText("npx");
    await user.clear(command);
    await user.type(command, "echo");
    await user.type(
      within(dialog).getByLabelText(/^Env/),
      "API_KEY=secret\nDEBUG=1",
    );
    await user.click(within(dialog).getByRole("button", { name: "Add" }));

    await waitFor(() => {
      expect(apiMock.saveMcp).toHaveBeenCalled();
      const [manifest, replace] = apiMock.saveMcp.mock.calls[0];
      expect(manifest.name).toBe("demo-mcp");
      expect(manifest.transport).toBe("stdio");
      expect(manifest.command).toBe("echo");
      expect(manifest.env).toEqual({ API_KEY: "secret", DEBUG: "1" });
      expect(replace).toBe(false);
    });

    expect(await screen.findByText("demo-mcp")).toBeInTheDocument();
  });

  it("Edit MCP loads manifest and saves with replace", async () => {
    const user = userEvent.setup();
    apiMock.seedAssets([
      {
        id: "mcp:demo-mcp",
        name: "demo-mcp",
        kind: "mcp",
        relative_path: "mcp/demo-mcp.json",
        auth_type: "none",
        detail: "echo",
      },
    ]);
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("tab", { name: "MCP" }));
    expect(await screen.findByText("demo-mcp")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Edit MCP" }),
    ).toBeInTheDocument();
    expect(apiMock.getMcp).toHaveBeenCalledWith("mcp:demo-mcp");
    const name = within(dialog).getByPlaceholderText("context7");
    expect(name).toBeEnabled();
    await user.clear(name);
    await user.type(name, "renamed-mcp");
    const command = within(dialog).getByPlaceholderText("npx");
    await user.clear(command);
    await user.type(command, "uvx");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    await waitFor(() => {
      expect(apiMock.saveMcp).toHaveBeenCalled();
      const [manifest, replace, assetId] = apiMock.saveMcp.mock.calls[0];
      expect(manifest.name).toBe("renamed-mcp");
      expect(manifest.command).toBe("uvx");
      expect(manifest.env).toEqual({ API_KEY: "from-edit" });
      expect(replace).toBe(false);
      expect(assetId).toBe("mcp:demo-mcp");
    });
  });

  it("Add HTTP MCP form saves url transport", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("tab", { name: "MCP" }));
    await user.click(screen.getByRole("button", { name: "Add MCP" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByPlaceholderText("context7"), "remote-mcp");
    await user.click(within(dialog).getByRole("radio", { name: "HTTP" }));
    expect(within(dialog).queryByPlaceholderText("npx")).not.toBeInTheDocument();
    expect(within(dialog).queryByLabelText(/^Env/)).not.toBeInTheDocument();
    expect(
      within(dialog).getByRole("radio", { name: "Bearer token" }),
    ).toBeInTheDocument();
    await user.type(
      within(dialog).getByPlaceholderText("https://mcp.example.com/mcp"),
      "https://mcp.example.com/mcp",
    );
    await user.type(
      within(dialog).getByPlaceholderText(/Authorization: Bearer/),
      "Authorization: Bearer tok",
    );
    await user.click(within(dialog).getByRole("button", { name: "Add" }));

    await waitFor(() => {
      expect(apiMock.saveMcp).toHaveBeenCalled();
      const [manifest] = apiMock.saveMcp.mock.calls[0];
      expect(manifest.name).toBe("remote-mcp");
      expect(manifest.transport).toBe("http");
      expect(manifest.url).toBe("https://mcp.example.com/mcp");
      expect(manifest.headers).toEqual({ Authorization: "Bearer tok" });
    });

    expect(await screen.findByText("remote-mcp")).toBeInTheDocument();
  });

  it("Add bearer MCP only needs token field", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("tab", { name: "MCP" }));
    await user.click(screen.getByRole("button", { name: "Add MCP" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByPlaceholderText("context7"), "lazy-mcp");
    await user.click(within(dialog).getByRole("radio", { name: "HTTP" }));
    await user.click(within(dialog).getByRole("radio", { name: "Bearer token" }));
    await user.type(
      within(dialog).getByPlaceholderText("https://mcp.example.com/mcp"),
      "https://www.ilazyape.com/mcp",
    );
    await user.type(
      within(dialog).getByLabelText(/^Token/),
      "ilazyape_account_abc",
    );
    await user.click(within(dialog).getByRole("button", { name: "Add" }));

    await waitFor(() => {
      expect(apiMock.saveMcp).toHaveBeenCalled();
      const [manifest] = apiMock.saveMcp.mock.calls[0];
      expect(manifest.auth_type).toBe("bearer");
      expect(manifest.headers).toEqual({
        Authorization: "Bearer ilazyape_account_abc",
      });
    });
  });

  it("Add rule form saves and lists the rule", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Add rule" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(
      within(dialog).getByLabelText(/^Content/),
      "Always prefer simple code",
    );
    await user.click(within(dialog).getByRole("button", { name: "Add" }));

    await waitFor(() => {
      expect(apiMock.saveRule).toHaveBeenCalledWith("Always prefer simple code");
    });

    expect(
      await screen.findByText("Always prefer simple code"),
    ).toBeInTheDocument();
  });

  it("Edit skill loads SKILL.md and saves the new text", async () => {
    apiMock.seedAssets([
      {
        id: "skill-1",
        name: "hello-skill",
        kind: "skill",
        relative_path: "skills/skill-1",
      },
    ]);
    apiMock.getSkillMd.mockResolvedValue("# Hello skill\n");
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    expect(await screen.findByText("hello-skill")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Edit hello-skill" }),
    ).toBeInTheDocument();
    const area = within(dialog).getByLabelText("SKILL.md");
    expect(area).toHaveValue("# Hello skill\n");
    await user.clear(area);
    await user.type(area, "# Updated skill");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    await waitFor(() => {
      expect(apiMock.updateSkillMd).toHaveBeenCalledWith(
        "skill-1",
        "# Updated skill",
      );
    });
  });

  it("Edit rule saves the same rule with new body", async () => {
    apiMock.seedAssets([
      {
        id: "rule:r-test001",
        name: "r-test001",
        kind: "rule",
        relative_path: "rules/r-test001.md",
        detail: "Old rule text",
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Edit rule" }),
    ).toBeInTheDocument();
    const area = within(dialog).getByLabelText(/^Content/);
    expect(area).toHaveValue("Old rule text");
    await user.clear(area);
    await user.type(area, "New rule text");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    await waitFor(() => {
      expect(apiMock.updateRule).toHaveBeenCalledWith(
        "rule:r-test001",
        "New rule text",
      );
    });
    expect(await screen.findByText("New rule text")).toBeInTheDocument();
    expect(screen.queryByText("Old rule text")).not.toBeInTheDocument();
  });

  it("dragging a library rule saves the new order", async () => {
    apiMock.seedAssets([
      {
        id: "rule:a",
        name: "a",
        kind: "rule",
        relative_path: "rules/a.md",
        detail: "Alpha rule",
      },
      {
        id: "rule:b",
        name: "b",
        kind: "rule",
        relative_path: "rules/b.md",
        detail: "Beta rule",
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    expect(screen.getByText("Alpha rule")).toBeInTheDocument();

    const handles = screen.getAllByRole("button", { name: "Drag to reorder" });
    const rows = screen.getAllByRole("listitem");
    fireEvent.pointerDown(handles[0], { button: 0 });
    fireEvent.pointerEnter(rows[1]);
    fireEvent.pointerUp(handles[0]);

    await waitFor(() => {
      expect(apiMock.reorderRules).toHaveBeenCalledWith(["rule:b", "rule:a"]);
    });
    const alpha = screen.getByText("Alpha rule");
    const beta = screen.getByText("Beta rule");
    expect(
      beta.compareDocumentPosition(alpha) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it("Agents submenu lists only agents the user adds", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    expect(screen.queryByRole("button", { name: "Cursor" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add agent" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Cursor")).toBeInTheDocument();
    expect(await within(dialog).findByText("Pi (WSL)")).toBeInTheDocument();
    await user.click(within(dialog).getByText("Pi"));
    await user.click(within(dialog).getByRole("button", { name: "Add" }));

    await waitFor(() => {
      expect(apiMock.addAgents).toHaveBeenCalledWith([
        { kind: "pi", runtime: { type: "native" } },
      ]);
      expect(screen.getByRole("button", { name: "Pi" })).toBeInTheDocument();
    });
    expect(screen.queryByRole("button", { name: "Cursor" })).not.toBeInTheDocument();
  });

  it("removes an agent from the list", async () => {
    apiMock.seedAgents();
    confirmMock.mockResolvedValueOnce(true);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "Cursor" }));
    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remove" }));
    await waitFor(() => {
      expect(apiMock.removeAgent).toHaveBeenCalledWith("agent-cursor:native");
      expect(screen.queryByRole("button", { name: "Cursor" })).not.toBeInTheDocument();
    });
    expect(screen.getByRole("button", { name: "Cursor (WSL)" })).toBeInTheDocument();
  });

  it("shows an error when removing an agent fails", async () => {
    apiMock.seedAgents();
    apiMock.removeAgent.mockRejectedValueOnce("cannot remove agent");
    confirmMock.mockResolvedValueOnce(true);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "Cursor" }));
    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remove" }));
    expect(await screen.findByText("cannot remove agent")).toBeInTheDocument();
  });

  it("shows a localized reason for a skipped asset instead of backend English", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "skill:demo",
        name: "demo",
        kind: "skill",
        relative_path: "skills/demo",
      },
    ]);
    apiMock.seedAgentToggle(
      "cursor",
      { type: "native" },
      "skill:demo",
      true,
      "skill_target_unmanaged",
    );
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "Cursor" }));

    expect(
      await screen.findByText(
        "A Skill with the same name is already there and not managed here; not overwritten",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Skipped"),
    ).toBeInTheDocument();
  });

  it("remembers the agent last chosen on each project", async () => {
    apiMock.seedAgents();
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "native" },
        path: "C:/work/one",
        name: "one",
        agents: [],
      },
      {
        id: "p2",
        runtime: { type: "native" },
        path: "C:/work/two",
        name: "two",
        agents: [],
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));
    await user.selectOptions(
      await screen.findByRole("combobox", { name: "For agent" }),
      "codex",
    );
    await user.click(screen.getByRole("button", { name: "two" }));
    expect(screen.getByRole("combobox", { name: "For agent" })).toHaveValue(
      "cursor",
    );
    await user.click(screen.getByRole("button", { name: "one" }));
    expect(screen.getByRole("combobox", { name: "For agent" })).toHaveValue(
      "codex",
    );
  });

  it("enables a library skill inside a project for the selected agent kind", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "skill:demo",
        name: "demo",
        kind: "skill",
        relative_path: "skills/demo",
      },
    ]);
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "native" },
        path: "C:/work/one",
        name: "one",
        agents: [],
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));

    const toggle = await screen.findByRole("switch");
    expect(toggle).not.toBeChecked();
    await user.click(toggle);

    await waitFor(() => {
      expect(apiMock.toggleAsset).toHaveBeenCalledWith({
        scope: "project",
        target_id: "p1",
        agent_kind: "cursor",
        asset_id: "skill:demo",
        enabled: true,
      });
    });
    expect(screen.getByRole("switch")).toBeChecked();
  });

  it("enables a library MCP inside a project", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "mcp:demo",
        name: "demo",
        kind: "mcp",
        relative_path: "mcp/demo.json",
        detail: "npx",
      },
    ]);
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "native" },
        path: "C:/work/one",
        name: "one",
        agents: [],
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));
    await user.click(await screen.findByRole("tab", { name: "MCP" }));

    await user.click(await screen.findByRole("switch"));
    await waitFor(() => {
      expect(apiMock.toggleAsset).toHaveBeenCalledWith({
        scope: "project",
        target_id: "p1",
        agent_kind: "cursor",
        asset_id: "mcp:demo",
        enabled: true,
      });
    });
  });

  it("locks a project skill that is enabled on the matching global agent", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "skill:demo",
        name: "demo",
        kind: "skill",
        relative_path: "skills/demo",
      },
    ]);
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "native" },
        path: "C:/work/one",
        name: "one",
        agents: [],
      },
    ]);
    apiMock.seedAgentToggle(
      "cursor",
      { type: "native" },
      "skill:demo",
      true,
    );
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));

    const toggle = await screen.findByRole("switch");
    expect(toggle).toBeChecked();
    expect(toggle).toBeDisabled();
    expect(screen.getByText("On globally")).toBeInTheDocument();
  });

  it("does not lock a native project when only a WSL agent enables the skill", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "skill:demo",
        name: "demo",
        kind: "skill",
        relative_path: "skills/demo",
      },
    ]);
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "native" },
        path: "C:/work/one",
        name: "one",
        agents: [],
      },
    ]);
    apiMock.seedAgentToggle(
      "cursor",
      { type: "wsl", distro: "Ubuntu" },
      "skill:demo",
      true,
    );
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));

    const toggle = await screen.findByRole("switch");
    expect(toggle).not.toBeChecked();
    expect(toggle).not.toBeDisabled();
  });

  it("locks a WSL project skill from the matching WSL agent", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "skill:demo",
        name: "demo",
        kind: "skill",
        relative_path: "skills/demo",
      },
    ]);
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "wsl", distro: "Ubuntu" },
        path: "/home/lin/one",
        name: "one",
        agents: [],
      },
    ]);
    apiMock.seedAgentToggle(
      "cursor",
      { type: "wsl", distro: "Ubuntu" },
      "skill:demo",
      true,
    );
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));

    const toggle = await screen.findByRole("switch");
    expect(toggle).toBeChecked();
    expect(toggle).toBeDisabled();
  });

  it("asks for an agent on the project runtime", async () => {
    apiMock.seedAgents({ type: "native" });
    apiMock.seedProjects([
      {
        id: "p1",
        runtime: { type: "wsl", distro: "Ubuntu" },
        path: "/home/lin/one",
        name: "one",
        agents: [],
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "one" }));

    expect(
      await screen.findByText("This project has no matching agent yet"),
    ).toBeInTheDocument();
  });

  it("switching to Codex (WSL) selects a separate agent target", async () => {
    apiMock.seedAgents();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Codex (WSL)" }));
    expect(
      screen.getByRole("heading", { name: "Codex" }),
    ).toBeInTheDocument();
    expect(screen.getByText("WSL · Ubuntu")).toBeInTheDocument();
    await waitFor(() => {
      expect(apiMock.listExternalAssets).toHaveBeenCalled();
    });
    const lastCall =
      apiMock.listExternalAssets.mock.calls[
        apiMock.listExternalAssets.mock.calls.length - 1
      ];
    expect(lastCall[0]).toBe("agent");
    expect(String(lastCall[1])).toContain("codex");
  });

  it("shows copy-merged actions only where the agent supports them", async () => {
    apiMock.seedAgents();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });

    await user.click(screen.getByRole("button", { name: "Cursor" }));

    expect(
      screen.queryByRole("button", { name: "Copy merged rules" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Rules" }));
    expect(
      await screen.findByRole("button", { name: "Copy merged rules" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Claude Code" }));
    expect(
      await screen.findByRole("button", { name: "View file" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Copy merged rules" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Codex" }));

    await waitFor(() => {
      expect(
        screen.getByText(/Codex has no global rules file/),
      ).toBeInTheDocument();
    });
    expect(
      screen.queryByRole("button", { name: "View file" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Pi" }));
    expect(
      await screen.findByRole("button", { name: "View file" }),
    ).toBeInTheDocument();
  });

  it("checking a rule keeps the list mounted", async () => {
    apiMock.seedAgents();
    apiMock.seedAssets([
      {
        id: "rule:bottom",
        name: "bottom",
        kind: "rule",
        relative_path: "rules/bottom.md",
        detail: "Bottom rule",
      },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(screen.getByRole("button", { name: "Cursor" }));
    await user.click(screen.getByRole("tab", { name: "Rules" }));
    await waitFor(() => {
      expect(apiMock.listExternalAssets).toHaveBeenCalled();
    });
    const calls = apiMock.listExternalAssets.mock.calls.length;

    await user.click(screen.getByRole("switch"));

    await waitFor(() => {
      expect(apiMock.toggleAsset).toHaveBeenCalled();
    });
    expect(apiMock.listExternalAssets.mock.calls.length).toBe(calls);
    expect(screen.queryByText(/Loading/)).not.toBeInTheDocument();
    expect(screen.getByText("Bottom rule")).toBeInTheDocument();
  });
});
