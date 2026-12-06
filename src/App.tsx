import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { confirm, open } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import {
  assembleEnabledRules,
  copyText,
  moveRule,
  orderAssets,
  ruleViewLabel,
} from "./rules";
import {
  AGENT_LABELS,
  ASSET_TAB_LABELS,
  ASSET_TABS,
  isLibraryEnabled,
  agentTargetLabel,
  buildAgentRuntimeOptions,
  parseTargetOptionKey,
  targetOptionKey,
  type AgentKind,
  type AppState,
  type AssetInfo,
  type AssetKind,
  type AssetToggle,
  type ExternalAsset,
  type McpManifest,
  type PlatformInfo,
  type RuleFileView,
  type Runtime,
} from "./types";
import "./App.css";

function App() {
  const [view, setView] = useState<"library" | "agents" | "projects">("library");
  const [platform, setPlatform] = useState<PlatformInfo | null>(null);
  const [distros, setDistros] = useState<string[]>([]);
  const [state, setState] = useState<AppState>({
    agents: [],
    projects: [],
  });
  const [assets, setAssets] = useState<AssetInfo[]>([]);
  const [assetTab, setAssetTab] = useState<AssetKind>("skill");
  const [projectAssetTab, setProjectAssetTab] =
    useState<AssetKind>("skill");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [importProgress, setImportProgress] = useState<string | null>(null);
  const [importSummary, setImportSummary] = useState<null | {
    imported: string[];
    skipped: string[];
    failed: { name: string; reason: string }[];
  }>(null);
  const [selectedAgentKey, setSelectedAgentKey] = useState("cursor:native");
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(null);
  const [projectAgentById, setProjectAgentById] = useState<
    Record<string, AgentKind>
  >({});
  const [addProjectOpen, setAddProjectOpen] = useState(false);
  const [addAgentsOpen, setAddAgentsOpen] = useState(false);
  const [mcpDialog, setMcpDialog] = useState<
    | null
    | { mode: "add" }
    | { mode: "edit"; assetId: string; initial: McpManifest }
  >(null);
  const [ruleDialog, setRuleDialog] = useState<
    null | { mode: "add" } | { mode: "edit"; asset: AssetInfo }
  >(null);
  const [skillDialog, setSkillDialog] = useState<null | {
    asset: AssetInfo;
    content: string;
  }>(null);
  const [externalAssets, setExternalAssets] = useState<ExternalAsset[]>([]);
  const [externalError, setExternalError] = useState<string | null>(null);
  const [targetLoading, setTargetLoading] = useState(false);
  const toggleLock = useRef(false);
  const draggingRuleId = useRef<string | null>(null);
  const dragOverRuleIdRef = useRef<string | null>(null);
  const [dragOverRuleId, setDragOverRuleId] = useState<string | null>(null);

  const refreshAssets = useCallback(async (_next?: AppState) => {
    const list = await api.scanAssets();
    setAssets(list);
  }, []);

  const bootstrap = useCallback(async () => {
    try {
      setError(null);
      const [p, s] = await Promise.all([api.getPlatform(), api.getState()]);
      setPlatform(p);
      setState(s);
      if (p.is_windows) {
        setDistros(await api.listWslDistros());
      }
      await refreshAssets(s);
      if (s.projects[0]) setSelectedProjectId(s.projects[0].id);
    } catch (e) {
      setError(String(e));
    }
  }, [refreshAssets]);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  const selectedAgent = useMemo(() => {
    try {
      const { kind, runtime } = parseTargetOptionKey(selectedAgentKey);
      return (
        state.agents.find(
          (a) =>
            a.kind === kind &&
            ((runtime.type === "native" && a.runtime.type === "native") ||
              (runtime.type === "wsl" &&
                a.runtime.type === "wsl" &&
                a.runtime.distro === runtime.distro)),
        ) ?? state.agents[0]
      );
    } catch {
      return state.agents[0];
    }
  }, [state.agents, selectedAgentKey]);
  const selectedProject = useMemo(
    () =>
      state.projects.find((p) => p.id === selectedProjectId) ?? state.projects[0],
    [state.projects, selectedProjectId],
  );
  const filteredAssets = useMemo(
    () => assets.filter((a) => a.kind === assetTab),
    [assets, assetTab],
  );
  const listedAssets = useMemo(
    () =>
      assetTab === "rule"
        ? orderAssets(filteredAssets, state.rule_order)
        : filteredAssets,
    [assetTab, filteredAssets, state.rule_order],
  );
  const targetOptions = useMemo(
    () => buildAgentRuntimeOptions(distros, platform?.is_windows ?? false),
    [distros, platform?.is_windows],
  );
  const addedAgentOptions = useMemo(() => {
    const wslCount = new Set(
      state.agents.flatMap((agent) =>
        agent.runtime.type === "wsl" ? [agent.runtime.distro] : [],
      ),
    ).size;
    return state.agents.map((agent) => ({
      key: targetOptionKey(agent.kind, agent.runtime),
      label: agentTargetLabel(agent.kind, agent.runtime, wslCount),
      kind: agent.kind,
      runtime: agent.runtime,
    }));
  }, [state.agents]);
  const agentsAvailableToAdd = useMemo(
    () =>
      targetOptions.filter(
        (opt) => !addedAgentOptions.some((added) => added.key === opt.key),
      ),
    [targetOptions, addedAgentOptions],
  );

  const projectAgentOptions = useMemo(() => {
    const seen = new Set<AgentKind>();
    const options: { kind: AgentKind; label: string }[] = [];
    for (const agent of state.agents) {
      if (seen.has(agent.kind)) continue;
      seen.add(agent.kind);
      options.push({ kind: agent.kind, label: AGENT_LABELS[agent.kind] });
    }
    return options;
  }, [state.agents]);
  const rememberedProjectKind = selectedProject
    ? projectAgentById[selectedProject.id]
    : undefined;
  const selectedProjectKind =
    (rememberedProjectKind &&
    projectAgentOptions.some((opt) => opt.kind === rememberedProjectKind)
      ? rememberedProjectKind
      : projectAgentOptions[0]?.kind) ?? null;
  const selectedProjectBinding = useMemo(
    () =>
      selectedProject?.agents.find(
        (binding) => binding.kind === selectedProjectKind,
      ),
    [selectedProject, selectedProjectKind],
  );
  const projectToggles = selectedProjectBinding?.toggles ?? {};
  // Identity only. Toggle updates replace the agent object but must not refetch:
  // refetch sets loading and unmounts the list, which jumps scroll to the top.
  const refreshExternal = useCallback(async () => {
    try {
      setExternalError(null);
      if (view === "agents" && selectedAgent) {
        const list = await api.listExternalAssets("agent", selectedAgent.id);
        setExternalAssets(list);
        return;
      }
      if (view === "projects" && selectedProject && selectedProjectKind) {
        const list = await api.listExternalAssets(
          "project",
          selectedProject.id,
          selectedProjectKind,
        );
        setExternalAssets(list);
        return;
      }
      setExternalAssets([]);
    } catch (e) {
      setExternalAssets([]);
      setExternalError(String(e));
    } finally {
      setTargetLoading(false);
    }
  }, [view, selectedAgent?.id, selectedProject?.id, selectedProjectKind]);

  useEffect(() => {
    if (view === "agents" || view === "projects") {
      void refreshExternal();
    } else {
      setExternalAssets([]);
      setExternalError(null);
      setTargetLoading(false);
    }
  }, [view, refreshExternal]);

  function onSelectAgentTarget(key: string) {
    if (key !== selectedAgentKey) {
      setTargetLoading(true);
      setExternalAssets([]);
      setSelectedAgentKey(key);
    }
    setView("agents");
  }

  function onSelectProjectTarget(kind: AgentKind) {
    if (!selectedProject || kind === selectedProjectKind) return;
    setExternalAssets([]);
    setExternalError(null);
    setProjectAgentById((prev) => ({ ...prev, [selectedProject.id]: kind }));
  }

  async function rescan() {
    try {
      setBusy(true);
      setError(null);
      await refreshAssets();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function importSkill() {
    try {
      setError(null);
      const selected = await open({
        multiple: true,
        directory: true,
        title: "Select skill folders",
      });
      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      if (paths.length === 0) return;

      setBusy(true);
      setImportSummary(null);
      setImportProgress(null);
      const imported: string[] = [];
      const skipped: string[] = [];
      const failed: { name: string; reason: string }[] = [];

      try {
        for (let index = 0; index < paths.length; index += 1) {
          const path = paths[index];
          const name = pathName(path);
          setImportProgress(
            `Importing ${index + 1}/${paths.length}: ${name}`,
          );
          try {
            await api.importSkill(path, false);
            imported.push(name);
          } catch (e) {
            const msg = String(e);
            if (msg.includes("already exists")) {
              const replace = await confirm(
                `${msg}\n\nReplace the existing skill?`,
              );
              if (replace) {
                try {
                  await api.importSkill(path, true);
                  imported.push(name);
                } catch (replaceError) {
                  failed.push({ name, reason: String(replaceError) });
                }
              } else {
                skipped.push(name);
              }
            } else {
              failed.push({ name, reason: msg });
            }
          }
        }

        setAssets(await api.scanAssets());
        setAssetTab("skill");
      } finally {
        setImportSummary({ imported, skipped, failed });
        setImportProgress(null);
        setBusy(false);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function importMcpFile() {
    try {
      setError(null);
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [
          {
            name: "MCP JSON",
            extensions: ["json"],
          },
        ],
        title: "Select Claude mcp.json",
      });
      if (!selected || Array.isArray(selected)) return;
      setBusy(true);
      try {
        const list = await api.importMcp(selected, false);
        setAssets(list);
        setAssetTab("mcp");
      } catch (e) {
        const msg = String(e);
        if (msg.includes("already exists")) {
          const replace = await confirm(`${msg}\n\nReplace the existing MCP?`);
          if (replace) {
            const list = await api.importMcp(selected, true);
            setAssets(list);
            setAssetTab("mcp");
          }
        } else {
          setError(msg);
        }
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onToggleAgent(assetId: string, enabled: boolean) {
    if (!selectedAgent || toggleLock.current) return;
    toggleLock.current = true;
    try {
      setBusy(true);
      setError(null);
      const next = await api.toggleAsset({
        scope: "agent",
        target_id: selectedAgent.id,
        asset_id: assetId,
        enabled,
      });
      setState(next);
    } catch (e) {
      setError(String(e));
    } finally {
      toggleLock.current = false;
      setBusy(false);
    }
  }

  async function onToggleProject(assetId: string, enabled: boolean) {
    if (!selectedProject || !selectedProjectKind || toggleLock.current) return;
    toggleLock.current = true;
    try {
      setBusy(true);
      setError(null);
      const next = await api.toggleAsset({
        scope: "project",
        target_id: selectedProject.id,
        agent_kind: selectedProjectKind,
        asset_id: assetId,
        enabled,
      });
      setState(next);
    } catch (e) {
      setError(String(e));
    } finally {
      toggleLock.current = false;
      setBusy(false);
    }
  }

  async function onReorderRules(fromId: string, toId: string) {
    const nextIds = moveRule(
      listedAssets.map((asset) => asset.id),
      fromId,
      toId,
    );
    if (!nextIds) return;
    const previous = state.rule_order;
    setState((current) => ({ ...current, rule_order: nextIds }));
    try {
      setBusy(true);
      setError(null);
      const mutation = await api.reorderRules(nextIds);
      setAssets(mutation.assets);
      setState(mutation.state);
    } catch (e) {
      setState((current) => ({ ...current, rule_order: previous }));
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onLibraryToggle(assetId: string, enabled: boolean) {
    if (toggleLock.current) return;
    toggleLock.current = true;
    try {
      setBusy(true);
      setError(null);
      setState(await api.setLibraryAssetEnabled(assetId, enabled));
    } catch (e) {
      setError(String(e));
    } finally {
      toggleLock.current = false;
      setBusy(false);
    }
  }

  async function openEditSkill(asset: AssetInfo) {
    try {
      setBusy(true);
      setError(null);
      const content = await api.getSkillMd(asset.id);
      setSkillDialog({ asset, content });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function openEditMcp(asset: AssetInfo) {
    try {
      setBusy(true);
      setError(null);
      const initial = await api.getMcp(asset.id);
      setMcpDialog({ mode: "edit", assetId: asset.id, initial });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onLibraryDelete(asset: AssetInfo) {
    const label =
      asset.kind === "rule"
        ? asset.detail?.trim()?.slice(0, 48) || asset.name
        : asset.name;
    const ok = await confirm(
      `Delete "${label}" from the library?\n\nIt will also be disabled and removed from every agent/project that uses it.`,
    );
    if (!ok) {
      return;
    }
    try {
      setBusy(true);
      setError(null);
      const next = await api.deleteLibraryAsset(asset.id);
      setAssets(next.assets);
      setState(next.state);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="app">
      <aside className="nav">
        <div className="brand">Agent Sync</div>
        <div className="nav-list">
          <div className="nav-group">
            <button
              type="button"
              className={`nav-label ${view === "library" ? "active" : ""}`}
              onClick={() => setView("library")}
            >
              Library
            </button>
            {ASSET_TABS.map((kind) => (
              <button
                key={kind}
                type="button"
                className={`nav-sub ${view === "library" && assetTab === kind ? "active" : ""}`}
                onClick={() => {
                  setView("library");
                  setAssetTab(kind);
                }}
              >
                {ASSET_TAB_LABELS[kind]}
              </button>
            ))}
          </div>
          <div className="nav-group">
            <button
              type="button"
              className={`nav-label ${view === "agents" ? "active" : ""}`}
              onClick={() => setView("agents")}
            >
              Agents
            </button>
            {addedAgentOptions.map((opt) => (
              <button
                key={opt.key}
                type="button"
                className={`nav-sub ${view === "agents" && selectedAgentKey === opt.key ? "active" : ""}`}
                onClick={() => onSelectAgentTarget(opt.key)}
              >
                {opt.label}
              </button>
            ))}
            <button
              type="button"
              className="nav-sub add"
              aria-label="Add agent"
              onClick={() => setAddAgentsOpen(true)}
            >
              Add
            </button>
          </div>
          <div className="nav-group">
            <button
              type="button"
              className={`nav-label ${view === "projects" ? "active" : ""}`}
              onClick={() => setView("projects")}
            >
              Projects
            </button>
            {state.projects.map((project) => (
              <button
                key={project.id}
                type="button"
                className={`nav-sub ${view === "projects" && selectedProject?.id === project.id ? "active" : ""}`}
                onClick={() => {
                  setSelectedProjectId(project.id);
                  setView("projects");
                }}
              >
                {project.name}
              </button>
            ))}
            <button
              type="button"
              className="nav-sub add"
              aria-label="Add project"
              onClick={() => setAddProjectOpen(true)}
            >
              Add
            </button>
          </div>
        </div>
        <div className="repo-box">
          <div className="repo-label">Unified repo</div>
          <div className="repo-path" title={state.unified_repo ?? undefined}>
            {state.unified_repo ?? "~/.agent-sync"}
          </div>
          <div className="meta">Fixed at ~/.agent-sync</div>
        </div>
      </aside>

      <main className="main">
        {error && <p className="error-banner">{error}</p>}

        {view === "library" && (
          <section>
            <header className="header">
              <div>
                <h1 className="title">Library</h1>
                <p className="sub">
                  Unified repo assets. Library Off is global: agents/projects
                  using the asset are unchecked and cannot enable it until
                  Library turns it On again.
                </p>
              </div>
              <button
                type="button"
                className="btn"
                disabled={busy}
                onClick={() => void rescan()}
              >
                Rescan
              </button>
            </header>

            <div className="tab-actions">
              {assetTab === "skill" && (
                <button
                  type="button"
                  className="btn primary"
                  disabled={busy}
                  onClick={() => void importSkill()}
                >
                  Import skills
                </button>
              )}
              {assetTab === "mcp" && (
                <>
                  <button
                    type="button"
                    className="btn primary"
                    disabled={busy}
                    onClick={() => setMcpDialog({ mode: "add" })}
                  >
                    Add MCP
                  </button>
                  <button
                    type="button"
                    className="btn"
                    disabled={busy}
                    onClick={() => void importMcpFile()}
                  >
                    Import MCP
                  </button>
                </>
              )}
              {assetTab === "rule" && (
                <button
                  type="button"
                  className="btn primary"
                  disabled={busy}
                  onClick={() => setRuleDialog({ mode: "add" })}
                >
                  Add rule
                </button>
              )}
            </div>

            {importProgress && (
              <p className="hint import-progress">{importProgress}</p>
            )}
            {importSummary && (
              <div className="import-summary" role="status">
                <div className="detail-head">
                  <strong>Import result</strong>
                  <button
                    type="button"
                    className="btn"
                    onClick={() => setImportSummary(null)}
                  >
                    Dismiss
                  </button>
                </div>
                <p className="meta">
                  Imported {importSummary.imported.length} · Skipped{" "}
                  {importSummary.skipped.length} · Failed{" "}
                  {importSummary.failed.length}
                </p>
                {importSummary.imported.length > 0 && (
                  <p className="hint">
                    Imported: {importSummary.imported.join(", ")}
                  </p>
                )}
                {importSummary.skipped.length > 0 && (
                  <p className="hint">
                    Skipped: {importSummary.skipped.join(", ")}
                  </p>
                )}
                {importSummary.failed.length > 0 && (
                  <ul className="import-failures">
                    {importSummary.failed.map((item, index) => (
                      <li key={`${item.name}:${index}`}>
                        <strong>{item.name}</strong>: {item.reason}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}

            <ul className="rows">
              {listedAssets.map((asset) => {
                const enabled = isLibraryEnabled(state, asset.id);
                return (
                  <li
                    key={asset.id}
                    className={`row library-row${dragOverRuleId === asset.id ? " drag-over" : ""}`}
                    data-rule-id={asset.kind === "rule" ? asset.id : undefined}
                    onPointerEnter={() => {
                      if (!draggingRuleId.current || asset.kind !== "rule") return;
                      dragOverRuleIdRef.current = asset.id;
                      setDragOverRuleId(asset.id);
                    }}
                  >
                    {asset.kind === "rule" ? (
                      <span
                        className="drag-handle"
                        role="button"
                        aria-label="Drag to reorder"
                        onPointerDown={(e) => {
                          if (busy || e.button !== 0 || draggingRuleId.current) return;
                          e.preventDefault();
                          draggingRuleId.current = asset.id;
                          dragOverRuleIdRef.current = asset.id;
                          setDragOverRuleId(asset.id);
                          const move = (ev: PointerEvent) => {
                            const hit = document.elementFromPoint(ev.clientX, ev.clientY);
                            const id = hit
                              ?.closest<HTMLElement>("[data-rule-id]")
                              ?.dataset.ruleId;
                            if (!id) return;
                            dragOverRuleIdRef.current = id;
                            setDragOverRuleId(id);
                          };
                          const up = () => {
                            window.removeEventListener("pointermove", move);
                            window.removeEventListener("pointerup", up);
                            const fromId = draggingRuleId.current;
                            const toId = dragOverRuleIdRef.current;
                            draggingRuleId.current = null;
                            dragOverRuleIdRef.current = null;
                            setDragOverRuleId(null);
                            if (fromId && toId) void onReorderRules(fromId, toId);
                          };
                          window.addEventListener("pointermove", move);
                          window.addEventListener("pointerup", up);
                        }}
                      >
                        <span />
                        <span />
                        <span />
                        <span />
                        <span />
                        <span />
                      </span>
                    ) : (
                      <span className="kind">{asset.kind}</span>
                    )}
                    <div>
                      {asset.kind === "rule" ? (
                        <div className="rule-body">
                          {asset.detail?.trim() || "(empty rule)"}
                        </div>
                      ) : (
                          <>
                          <div className="name">{asset.name}</div>
                          {(asset.auth_type ||
                            (asset.kind === "mcp" && asset.detail)) && (
                            <div className="meta">
                              {[
                                asset.auth_type
                                  ? `auth: ${asset.auth_type}`
                                  : null,
                                asset.kind === "mcp" ? asset.detail : null,
                              ]
                                .filter(Boolean)
                                .join(" · ")}
                            </div>
                          )}
                        </>
                      )}
                    </div>
                    <div className="library-actions">
                      <label className="switch">
                        <input
                          type="checkbox"
                          checked={enabled}
                          aria-label={`Library enable ${asset.name}`}
                          onChange={(e) =>
                            void onLibraryToggle(asset.id, e.target.checked)
                          }
                        />
                        <span>{enabled ? "On" : "Off"}</span>
                      </label>
                      {asset.kind === "skill" && (
                        <button
                          type="button"
                          className="btn"
                          disabled={busy}
                          onClick={() => void openEditSkill(asset)}
                        >
                          Edit
                        </button>
                      )}
                      {asset.kind === "mcp" && (
                        <button
                          type="button"
                          className="btn"
                          disabled={busy}
                          onClick={() => void openEditMcp(asset)}
                        >
                          Edit
                        </button>
                      )}
                      {isEditableRule(asset) && (
                        <button
                          type="button"
                          className="btn"
                          disabled={busy}
                          onClick={() =>
                            setRuleDialog({ mode: "edit", asset })
                          }
                        >
                          Edit
                        </button>
                      )}
                      <button
                        type="button"
                        className="btn danger"
                        disabled={busy}
                        onClick={() => void onLibraryDelete(asset)}
                      >
                        Delete
                      </button>
                    </div>
                  </li>
                );
              })}
              {listedAssets.length === 0 && (
                <li className="empty">{libraryEmptyMessage(assetTab)}</li>
              )}
            </ul>
          </section>
        )}

        {view === "agents" && (
          <section>
            <header className="header">
              <div>
                <h1 className="title">
                  {selectedAgent
                    ? agentTargetLabel(
                        selectedAgent.kind,
                        selectedAgent.runtime,
                        new Set(
                          state.agents.flatMap((agent) =>
                            agent.runtime.type === "wsl" ? [agent.runtime.distro] : [],
                          ),
                        ).size,
                      )
                    : "Agents"}
                </h1>
              </div>
            </header>
            {selectedAgent ? (
              <div>
                <div className="detail-head">
                  <button
                    type="button"
                    className="btn"
                    onClick={() => {
                      const removedId = selectedAgent.id;
                      void api
                        .removeAgent(removedId)
                        .then((next) => {
                          setState(next);
                          const removed = next.agents.every(
                            (agent) => agent.id !== removedId,
                          );
                          if (!removed) return;
                          const fallback = next.agents[0];
                          if (fallback) {
                            setSelectedAgentKey(
                              targetOptionKey(fallback.kind, fallback.runtime),
                            );
                          }
                        })
                        .catch((e) => setError(String(e)));
                    }}
                  >
                    Remove
                  </button>
                </div>
                <div className="target-bar">
                  <div className="detail-actions">
                    {targetLoading ? (
                      <span className="pill loading" aria-live="polite">
                        Loading…
                      </span>
                    ) : (
                      <span className="pill">
                        {
                          Object.values(selectedAgent.toggles).filter(
                            (t) => t.status === "on",
                          ).length
                        }{" "}
                        on ·{" "}
                        {
                          Object.values(selectedAgent.toggles).filter(
                            (t) => t.status === "skipped",
                          ).length
                        }{" "}
                        skipped
                      </span>
                    )}
                  </div>
                </div>

                {targetLoading ? (
                  <p className="hint target-loading">Loading agent…</p>
                ) : (
                  <>
                    <AssetKindTabs value={assetTab} onChange={setAssetTab} />

                    <TogglePanel
                      assets={assets}
                      toggles={selectedAgent.toggles}
                      busy={busy}
                      agentKind={selectedAgent.kind}
                      assetKind={assetTab}
                      scope="agent"
                      libraryEnabled={state.library_enabled}
                      ruleOrder={state.rule_order}
                      onToggle={onToggleAgent}
                      loadRuleFile={() =>
                        api.readMergedRule({
                          scope: "agent",
                          target_id: selectedAgent.id,
                        })
                      }
                    />
                    <ExternalAssetsPanel
                      items={externalAssets}
                      kind={assetTab}
                      scope="agent"
                      error={externalError}
                      onRefresh={() => void refreshExternal()}
                    />
                  </>
                )}
              </div>
            ) : (
              <p className="empty">No agent yet.</p>
            )}
          </section>
        )}

        {view === "projects" && (
          <section>
            <header className="header">
              <div>
                <h1 className="title">{selectedProject?.name ?? "Projects"}</h1>
                {selectedProject && (
                  <p className="sub">{selectedProject.path}</p>
                )}
              </div>
            </header>
            {state.projects.length === 0 || !selectedProject ? (
              <p className="empty">No project yet.</p>
            ) : (
                  <div>
                    <div className="detail-head">
                      <button
                        type="button"
                        className="btn"
                        onClick={() =>
                          void api
                            .removeProject(selectedProject.id)
                            .then((next) => {
                              setState(next);
                              setSelectedProjectId(
                                next.projects[0]?.id ?? null,
                              );
                            })
                            .catch((e) => setError(String(e)))
                        }
                      >
                        Remove
                      </button>
                    </div>
                    {projectAgentOptions.length === 0 || !selectedProjectKind ? (
                      <p className="empty">Add an agent first.</p>
                    ) : (
                      <>
                        <div className="target-bar">
                          <label className="field compact">
                            <span className="meta">Agent</span>
                            <select
                              aria-label="Project agent"
                              value={selectedProjectKind}
                              onChange={(e) =>
                                onSelectProjectTarget(e.target.value as AgentKind)
                              }
                            >
                              {projectAgentOptions.map((opt) => (
                                <option key={opt.kind} value={opt.kind}>
                                  {opt.label}
                                </option>
                              ))}
                            </select>
                          </label>
                        </div>
                        <AssetKindTabs
                          value={projectAssetTab}
                          kinds={["skill", "mcp"]}
                          onChange={setProjectAssetTab}
                        />
                        <TogglePanel
                          assets={assets}
                          toggles={projectToggles}
                          busy={busy}
                          agentKind={selectedProjectKind}
                          assetKind={projectAssetTab}
                          scope="project"
                          libraryEnabled={state.library_enabled}
                          ruleOrder={state.rule_order}
                          onToggle={onToggleProject}
                        />
                        <ExternalAssetsPanel
                          items={externalAssets}
                          kind={projectAssetTab}
                          scope="project"
                          error={externalError}
                          onRefresh={() => void refreshExternal()}
                        />
                      </>
                    )}
                  </div>
            )}
          </section>
        )}
      </main>

      {addAgentsOpen && (
        <AddAgentsDialog
          options={agentsAvailableToAdd}
          busy={busy}
          onClose={() => setAddAgentsOpen(false)}
          onAdd={async (picked) => {
            const next = await api.addAgents(
              picked.map((opt) => ({ kind: opt.kind, runtime: opt.runtime })),
            );
            setState(next);
            const added = next.agents[next.agents.length - 1];
            if (added) {
              setSelectedAgentKey(targetOptionKey(added.kind, added.runtime));
              setView("agents");
            }
            setAddAgentsOpen(false);
          }}
        />
      )}

      {addProjectOpen && (
        <AddProjectDialog
          onClose={() => setAddProjectOpen(false)}
          onSubmit={async (path) => {
            const next = await api.addProject(path);
            setState(next);
            setSelectedProjectId(
              next.projects[next.projects.length - 1]?.id ?? null,
            );
            setAddProjectOpen(false);
          }}
        />
      )}

      {mcpDialog && (
        <McpDialog
          mode={mcpDialog.mode}
          assetId={mcpDialog.mode === "edit" ? mcpDialog.assetId : null}
          initial={mcpDialog.mode === "edit" ? mcpDialog.initial : null}
          busy={busy}
          onClose={() => setMcpDialog(null)}
          onSaved={(mutation) => {
            setAssets(mutation.assets);
            setState(mutation.state);
            setAssetTab("mcp");
            setMcpDialog(null);
          }}
          onError={setError}
          setBusy={setBusy}
        />
      )}

      {skillDialog && (
        <SkillDialog
          asset={skillDialog.asset}
          content={skillDialog.content}
          busy={busy}
          onClose={() => setSkillDialog(null)}
          onSaved={(mutation) => {
            setAssets(mutation.assets);
            setState(mutation.state);
            setAssetTab("skill");
            setSkillDialog(null);
          }}
          onError={setError}
          setBusy={setBusy}
        />
      )}

      {ruleDialog && (
        <RuleDialog
          mode={ruleDialog.mode}
          asset={ruleDialog.mode === "edit" ? ruleDialog.asset : null}
          busy={busy}
          onClose={() => setRuleDialog(null)}
          onSaved={(next) => {
            setAssets(next.assets);
            if (next.state) setState(next.state);
            setAssetTab("rule");
            setRuleDialog(null);
          }}
          onError={setError}
          setBusy={setBusy}
        />
      )}
    </div>
  );
}

function pathName(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const parts = trimmed.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function libraryEmptyMessage(kind: AssetKind) {
  if (kind === "skill") {
    return "No skills yet. Import a skill folder, or add under ~/.agent-sync/skills.";
  }
  if (kind === "mcp") {
    return "No MCP yet. Add or import a manifest under ~/.agent-sync/mcp.";
  }
  return "No rules yet. Add a rule, or place markdown under ~/.agent-sync/rules.";
}

function assetHint(
  agentKind: AgentKind,
  assetKind: AssetKind,
  scope: "agent" | "project",
): string {
  if (assetKind === "skill") {
    const target = scope === "project" ? "project folder" : "agent";
    return `Skills are copied into the ${target} (SKILL.md agentSync). Re-toggle after library updates. Unmanaged targets are skipped.`;
  }
  if (assetKind === "mcp") {
    const target = scope === "project" ? "project config" : "agent config";
    return `MCP merges into the ${target} with _agentSync. Missing auth is marked for follow-up.`;
  }
  if (agentKind === "codex") {
    return "Codex has no global rules file.";
  }
  if (agentKind === "pi") {
    return "Rules merge into ~/.pi/agent/AGENTS.md (agentSync). User-owned file without meta is read-only.";
  }
  if (agentKind === "cursor") {
    return "Check the rules to include, then copy them into Cursor User Rules.";
  }
  return "Rules merge into .claude/CLAUDE.md (agentSync). User-owned files without meta are read-only.";
}

function AssetKindTabs({
  value,
  onChange,
  kinds = ASSET_TABS,
}: {
  value: AssetKind;
  onChange: (kind: AssetKind) => void;
  kinds?: AssetKind[];
}) {
  return (
    <div className="subtabs asset-tabs" role="tablist" aria-label="Asset type">
      {kinds.map((kind) => (
        <button
          key={kind}
          type="button"
          role="tab"
          aria-selected={value === kind}
          className={`subtab ${value === kind ? "on" : ""}`}
          onClick={() => onChange(kind)}
        >
          {ASSET_TAB_LABELS[kind]}
        </button>
      ))}
    </div>
  );
}

function ExternalAssetsPanel({
  items,
  kind,
  scope,
  error,
  onRefresh,
}: {
  items: ExternalAsset[];
  kind: AssetKind;
  scope: "agent" | "project";
  error: string | null;
  onRefresh: () => void;
}) {
  const filtered = items.filter((item) => item.kind === kind);
  const where = scope === "agent" ? "on this agent" : "in this project";
  return (
    <div className="external-panel">
      <div className="detail-head">
        <h2 className="detail-title">
          {scope === "agent" ? "Already on agent" : "Already in project"}
        </h2>
        <button type="button" className="btn" onClick={onRefresh}>
          Refresh
        </button>
      </div>
      <p className="hint">
        User-installed {ASSET_TAB_LABELS[kind].toLowerCase()} {where}.
        Display only — not editable here.
      </p>
      {error && <p className="error-banner">{error}</p>}
      <ul className="toggle-list">
        {filtered.map((item) => (
          <li
            key={`${item.kind}:${item.name}:${item.path}`}
            className="toggle-row"
          >
            <div>
              {item.kind === "rule" ? (
                <div className="rule-body">
                  {item.detail?.trim() || item.name}
                </div>
              ) : (
                <div className="name">{item.name}</div>
              )}
              <div className="meta repo-path" title={item.path}>
                {item.path}
              </div>
            </div>
            <span className="pill">Read-only</span>
          </li>
        ))}
        {filtered.length === 0 && !error && (
          <li className="empty">
            No external {ASSET_TAB_LABELS[kind].toLowerCase()} found {where}.
          </li>
        )}
      </ul>
    </div>
  );
}

function TogglePanel({
  assets,
  toggles,
  busy,
  agentKind,
  assetKind,
  scope,
  libraryEnabled,
  ruleOrder,
  onToggle,
  loadRuleFile,
}: {
  assets: AssetInfo[];
  toggles: Record<string, AssetToggle>;
  busy: boolean;
  agentKind: AgentKind;
  assetKind: AssetKind;
  scope: "agent" | "project";
  libraryEnabled?: Record<string, boolean> | null;
  ruleOrder?: string[] | null;
  onToggle: (assetId: string, enabled: boolean) => void;
  loadRuleFile?: () => Promise<RuleFileView>;
}) {
  const [copyState, setCopyState] = useState<
    "idle" | "copied" | "empty" | "error"
  >("idle");
  const [ruleFile, setRuleFile] = useState<RuleFileView | null>(null);
  const [ruleFileError, setRuleFileError] = useState<string | null>(null);
  const [ruleFileBusy, setRuleFileBusy] = useState(false);
  const visible = orderAssets(
    assets.filter((a) => a.kind === assetKind),
    assetKind === "rule" ? ruleOrder : null,
  );
  const showCopyAssembled = agentKind === "cursor" && assetKind === "rule";
  const viewLabel =
    assetKind === "rule" ? ruleViewLabel(agentKind) : null;

  useEffect(() => {
    setRuleFile(null);
    setRuleFileError(null);
  }, [agentKind]);

  async function openRuleFile() {
    if (!loadRuleFile) return;
    try {
      setRuleFileBusy(true);
      setRuleFileError(null);
      setRuleFile(await loadRuleFile());
    } catch (e) {
      setRuleFile(null);
      setRuleFileError(String(e));
    } finally {
      setRuleFileBusy(false);
    }
  }

  async function copyAssembledRules() {
    const text = assembleEnabledRules(assets, toggles, ruleOrder);
    if (!text) {
      setCopyState("empty");
      window.setTimeout(() => setCopyState("idle"), 1600);
      return;
    }
    try {
      await copyText(text);
      setCopyState("copied");
    } catch {
      setCopyState("error");
    }
    window.setTimeout(() => setCopyState("idle"), 1600);
  }

  return (
    <div>
      {(viewLabel || showCopyAssembled) && (
        <div className="tab-actions">
          {viewLabel && (
            <button
              type="button"
              className="btn"
              disabled={busy || ruleFileBusy || !loadRuleFile}
              onClick={() => void openRuleFile()}
            >
              {viewLabel}
            </button>
          )}
          {showCopyAssembled && (
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() => void copyAssembledRules()}
            title="Copy enabled rules as plain text for Cursor User Rules"
          >
            {copyState === "copied"
              ? "Copied"
              : copyState === "empty"
                ? "Nothing enabled"
                : copyState === "error"
                  ? "Copy failed"
                  : "Copy for User Rules"}
          </button>
          )}
        </div>
      )}
      {(ruleFile || ruleFileError) && viewLabel && (
        <div className="dialog-backdrop" role="presentation">
          <div className="dialog wide" role="dialog" aria-modal="true">
            <div className="dialog-header">
              <h2>{viewLabel}</h2>
              <button
                type="button"
                className="dialog-close"
                aria-label="Close"
                onClick={() => {
                  setRuleFile(null);
                  setRuleFileError(null);
                }}
              >
                ×
              </button>
            </div>
            {ruleFileError && <p className="error-banner">{ruleFileError}</p>}
            {ruleFile && (
              <>
                <div className="meta repo-path" title={ruleFile.path}>
                  {ruleFile.path}
                </div>
                {ruleFile.content == null ? (
                  <p className="hint">Not written yet.</p>
                ) : (
                  <pre className="rule-preview">{ruleFile.content}</pre>
                )}
              </>
            )}
          </div>
        </div>
      )}
      <ul className="toggle-list">
        {visible.map((asset) => {
          const toggle = toggles[asset.id];
          const enabled = toggle?.enabled ?? false;
          const status = toggle?.status ?? "off";
          const lockedOff = !isLibraryEnabled(
            { agents: [], projects: [], library_enabled: libraryEnabled },
            asset.id,
          );
          return (
            <li key={asset.id} className="toggle-row">
              <div>
                {asset.kind === "rule" ? (
                  <>
                    <div className="rule-body">
                      {asset.detail?.trim() || "(empty rule)"}
                    </div>
                    <div className="meta">
                      RULE
                      {toggle?.message ? ` · ${toggle.message}` : ""}
                      {lockedOff ? " · Disabled in library" : ""}
                    </div>
                  </>
                ) : (
                  <>
                    <div className="name">{asset.name}</div>
                    <div className="meta">
                      {asset.kind.toUpperCase()}
                      {toggle?.message ? ` · ${toggle.message}` : ""}
                      {lockedOff ? " · Disabled in library" : ""}
                    </div>
                  </>
                )}
              </div>
              <div className="state-wrap">
                {status === "skipped" && (
                  <span className="state skipped">Skipped</span>
                )}
                {status === "error" && (
                  <span className="state error">Error</span>
                )}
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={enabled && !lockedOff}
                    disabled={lockedOff}
                    title={
                      lockedOff
                        ? "Enable this asset in Library first"
                        : undefined
                    }
                    onChange={(e) => onToggle(asset.id, e.target.checked)}
                  />
                  <span>{enabled && !lockedOff ? "On" : "Off"}</span>
                </label>
              </div>
            </li>
          );
        })}
        {visible.length === 0 && (
          <li className="empty">
            No {ASSET_TAB_LABELS[assetKind].toLowerCase()} in ~/.agent-sync
            yet.
          </li>
        )}
      </ul>
      <p className="hint">{assetHint(agentKind, assetKind, scope)}</p>
    </div>
  );
}

function AddAgentsDialog({
  options,
  busy,
  onClose,
  onAdd,
}: {
  options: { key: string; label: string; kind: AgentKind; runtime: Runtime }[];
  busy: boolean;
  onClose: () => void;
  onAdd: (
    picked: { key: string; label: string; kind: AgentKind; runtime: Runtime }[],
  ) => Promise<void>;
}) {
  const [picked, setPicked] = useState<string[]>([]);
  const [err, setErr] = useState<string | null>(null);

  function toggle(key: string) {
    setPicked((current) =>
      current.includes(key)
        ? current.filter((item) => item !== key)
        : [...current, key],
    );
  }

  async function submit() {
    const chosen = options.filter((opt) => picked.includes(opt.key));
    if (chosen.length === 0) return;
    try {
      setErr(null);
      await onAdd(chosen);
    } catch (e) {
      setErr(String(e));
    }
  }

  return (
    <div className="dialog-backdrop" role="presentation">
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-header">
          <h2>Add agent</h2>
          <button
            type="button"
            className="dialog-close"
            aria-label="Close"
            onClick={onClose}
          >
            ×
          </button>
        </div>
        {err && <p className="error-banner">{err}</p>}
        {options.length === 0 ? (
          <p className="hint">Nothing left to add.</p>
        ) : (
          <ul className="rows">
            {options.map((opt) => (
              <li key={opt.key} className="row">
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={picked.includes(opt.key)}
                    onChange={() => toggle(opt.key)}
                  />
                  <span>{opt.label}</span>
                </label>
              </li>
            ))}
          </ul>
        )}
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={busy || picked.length === 0}
            onClick={() => void submit()}
          >
            Add
          </button>
        </div>
      </div>
    </div>
  );
}

function AddProjectDialog({
  onClose,
  onSubmit,
}: {
  onClose: () => void;
  onSubmit: (path: string) => Promise<void>;
}) {
  const [path, setPath] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function pickPath() {
    const dir = await open({
      directory: true,
      multiple: false,
    });
    if (!dir || Array.isArray(dir)) return;
    setPath(dir);
  }

  async function submit() {
    try {
      setSaving(true);
      setErr(null);
      if (!path) {
        setErr("Choose a project folder.");
        return;
      }
      await onSubmit(path);
    } catch (e) {
      setErr(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
    >
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-header">
          <h2>Add project</h2>
          <button
            type="button"
            className="dialog-close"
            aria-label="Close"
            onClick={onClose}
          >
            ×
          </button>
        </div>
        {err && <p className="error-banner">{err}</p>}
        <div className="field">
          <span>Project folder</span>
          <div className="repo-path">{path ?? "Not chosen"}</div>
          <button
            type="button"
            className="btn"
            onClick={() => void pickPath()}
          >
            Choose folder
          </button>
        </div>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={saving}
            onClick={() => void submit()}
          >
            Add
          </button>
        </div>
      </div>
    </div>
  );
}

function formatKeyValueText(map?: Record<string, string> | null): string {
  if (!map) return "";
  return Object.entries(map)
    .map(([k, v]) => `${k}=${v}`)
    .join("\n");
}

function parseKeyValueLines(
  text: string,
  label: string,
): Record<string, string> | string {
  const out: Record<string, string> = {};
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const colon = trimmed.indexOf(":");
    const eq = trimmed.indexOf("=");
    let key = "";
    let value = "";
    if (colon > 0 && (eq < 0 || colon < eq)) {
      key = trimmed.slice(0, colon).trim();
      value = trimmed.slice(colon + 1).trim();
    } else if (eq > 0) {
      key = trimmed.slice(0, eq).trim();
      value = trimmed.slice(eq + 1).trim();
    } else {
      return `Invalid ${label} line: ${trimmed}`;
    }
    if (!key) return `Invalid ${label} line: ${trimmed}`;
    out[key] = value;
  }
  return out;
}

function extractBearerToken(
  headers?: Record<string, string> | null,
): string {
  if (!headers) return "";
  for (const [key, value] of Object.entries(headers)) {
    const lower = key.toLowerCase();
    if (lower !== "authorization") continue;
    const trimmed = value.trim();
    const match = trimmed.match(/^Bearer\s+(.+)$/i);
    return (match?.[1] ?? trimmed).trim();
  }
  return "";
}

function headersWithoutAuthorization(
  headers: Record<string, string>,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(headers)) {
    const lower = key.toLowerCase();
    if (lower === "authorization") continue;
    out[key] = value;
  }
  return out;
}

function seedMcpAuthType(initial: McpManifest | null): string {
  const auth = (initial?.auth_type ?? "none").trim().toLowerCase();
  if (auth === "bearer") return "bearer";
  if (extractBearerToken(initial?.headers)) return "bearer";
  return initial?.auth_type ?? "none";
}

function authChoices(transport: "stdio" | "http" | "sse"): Array<[string, string]> {
  if (transport === "stdio") return [];
  return [
    ["none", "none"],
    ["bearer", "authorization bearer"],
  ];
}

function McpDialog({
  mode,
  assetId,
  initial,
  busy,
  onClose,
  onSaved,
  onError,
  setBusy,
}: {
  mode: "add" | "edit";
  assetId: string | null;
  initial: McpManifest | null;
  busy: boolean;
  onClose: () => void;
  onSaved: (mutation: {
    assets: AssetInfo[];
    state: AppState;
  }) => void;
  onError: (msg: string | null) => void;
  setBusy: (v: boolean) => void;
}) {
  const editing = mode === "edit";
  const seedTransport = ((): "stdio" | "http" | "sse" => {
    const t = (initial?.transport ?? "").trim().toLowerCase();
    if (t === "http" || t === "sse" || t === "stdio") return t;
    if (initial?.url?.trim()) return "http";
    return "stdio";
  })();
  const [name, setName] = useState(initial?.name ?? "");
  const [transport, setTransport] = useState<"stdio" | "http" | "sse">(
    seedTransport,
  );
  const [command, setCommand] = useState(initial?.command ?? "npx");
  const [argsText, setArgsText] = useState((initial?.args ?? []).join(" "));
  const [url, setUrl] = useState(initial?.url ?? "");
  const seededAuth = seedMcpAuthType(initial);
  const [headersText, setHeadersText] = useState(
    formatKeyValueText(
      seededAuth === "bearer"
        ? headersWithoutAuthorization(initial?.headers ?? {})
        : initial?.headers,
    ),
  );
  const [authType, setAuthType] = useState(() =>
    authChoices(seedTransport).some(([value]) => value === seededAuth)
      ? seededAuth
      : "none",
  );
  const [bearerToken, setBearerToken] = useState(
    extractBearerToken(initial?.headers),
  );
  const [envText, setEnvText] = useState(formatKeyValueText(initial?.env));
  const [localError, setLocalError] = useState<string | null>(null);

  async function submit(replace: boolean) {
    const trimmedName = name.trim();
    if (!trimmedName) {
      setLocalError("Name is required.");
      return;
    }
    const remote = transport === "http" || transport === "sse";
    if (remote) {
      const trimmedUrl = url.trim();
      if (!trimmedUrl) {
        setLocalError("URL is required for HTTP/SSE MCP.");
        return;
      }
      if (
        !(
          trimmedUrl.startsWith("http://") ||
          trimmedUrl.startsWith("https://")
        )
      ) {
        setLocalError("URL must start with http:// or https://");
        return;
      }
      const parsed = parseKeyValueLines(headersText, "header");
      if (typeof parsed === "string") {
        setLocalError(parsed);
        return;
      }
      let headers = parsed;
      let resolvedAuth = authType;
      if (authType === "bearer") {
        const token = bearerToken.trim().replace(/^Bearer\s+/i, "");
        if (!token) {
          setLocalError("Bearer token is required.");
          return;
        }
        headers = {
          ...headersWithoutAuthorization(headers),
          Authorization: `Bearer ${token}`,
        };
        resolvedAuth = "bearer";
      }
      try {
        setBusy(true);
        setLocalError(null);
        onError(null);
        const mutation = await api.saveMcp(
          {
            name: trimmedName,
            transport,
            url: trimmedUrl,
            headers,
            auth_type: resolvedAuth,
          },
          editing ? false : replace,
          editing ? assetId : null,
        );
        onSaved(mutation);
      } catch (e) {
        const msg = String(e);
        if (!editing && !replace && msg.includes("already exists")) {
          const ok = await confirm(`${msg}\n\nReplace the existing MCP?`);
          if (ok) {
            await submit(true);
            return;
          }
        }
        setLocalError(msg);
      } finally {
        setBusy(false);
      }
      return;
    }

    const trimmedCommand = command.trim();
    if (!trimmedCommand) {
      setLocalError("Command is required for stdio MCP.");
      return;
    }
    const args = argsText
      .trim()
      .split(/\s+/)
      .map((s) => s.trim())
      .filter(Boolean);
    const env = parseKeyValueLines(envText, "env");
    if (typeof env === "string") {
      setLocalError(env);
      return;
    }
    try {
      setBusy(true);
      setLocalError(null);
      onError(null);
      const mutation = await api.saveMcp(
        {
          name: trimmedName,
          transport: "stdio",
          command: trimmedCommand,
          args,
          env,
          auth_type: "none",
        },
        editing ? false : replace,
        editing ? assetId : null,
      );
      onSaved(mutation);
    } catch (e) {
      const msg = String(e);
      if (!editing && !replace && msg.includes("already exists")) {
        const ok = await confirm(`${msg}\n\nReplace the existing MCP?`);
        if (ok) {
          await submit(true);
          return;
        }
      }
      setLocalError(msg);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
    >
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-header">
          <h2>{editing ? "Edit MCP" : "Add MCP"}</h2>
          <button
            type="button"
            className="dialog-close"
            aria-label="Close"
            onClick={onClose}
          >
            ×
          </button>
        </div>
        {localError && <p className="error-banner">{localError}</p>}
        <label className="field">
          <span>Name</span>
          <input
            className="text-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="context7"
          />
        </label>
        <label className="field">
          <span>Transport</span>
          <select
            value={transport}
            onChange={(e) => {
              const next = e.target.value as "stdio" | "http" | "sse";
              setTransport(next);
              if (!authChoices(next).some(([value]) => value === authType)) {
                setAuthType("none");
              }
            }}
          >
            <option value="stdio">stdio</option>
            <option value="http">http</option>
            <option value="sse">sse</option>
          </select>
        </label>
        {transport !== "stdio" && (
          <label className="field">
            <span>Auth type</span>
            <select
              value={authType}
              onChange={(e) => setAuthType(e.target.value)}
            >
              {authChoices(transport).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>
          </label>
        )}
        {transport === "stdio" ? (
          <>
            <label className="field">
              <span>Command</span>
              <input
                className="text-input"
                value={command}
                onChange={(e) => setCommand(e.target.value)}
                placeholder="npx"
              />
            </label>
            <label className="field">
              <span>Args (space-separated)</span>
              <input
                className="text-input"
                value={argsText}
                onChange={(e) => setArgsText(e.target.value)}
                placeholder="-y @upstash/context7-mcp"
              />
            </label>
            <label className="field">
              <span>Env (optional, one per line: KEY=VALUE)</span>
              <textarea
                className="text-input"
                rows={3}
                value={envText}
                onChange={(e) => setEnvText(e.target.value)}
                placeholder={"API_KEY=…\nHOME=/tmp"}
              />
            </label>
          </>
        ) : (
          <>
            <label className="field">
              <span>URL</span>
              <input
                className="text-input"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://mcp.example.com/mcp"
              />
            </label>
            {authType === "bearer" ? (
              <>
                <label className="field">
                  <span>Bearer token</span>
                  <input
                    className="text-input"
                    type="password"
                    value={bearerToken}
                    onChange={(e) => setBearerToken(e.target.value)}
                    placeholder="paste token (Bearer prefix optional)"
                    autoComplete="off"
                  />
                </label>
                <label className="field">
                  <span>Extra headers (optional)</span>
                  <textarea
                    className="text-input"
                    rows={2}
                    value={headersText}
                    onChange={(e) => setHeadersText(e.target.value)}
                    placeholder="X-Api-Key: …"
                  />
                </label>
              </>
            ) : (
              <label className="field">
                <span>Headers (optional, one per line: Key: Value)</span>
                <textarea
                  className="text-input"
                  rows={3}
                  value={headersText}
                  onChange={(e) => setHeadersText(e.target.value)}
                  placeholder={"Authorization: Bearer …\nX-Api-Key=…"}
                />
              </label>
            )}
          </>
        )}
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={busy}
            onClick={() => void submit(editing)}
          >
            {editing ? "Save" : "Add"}
          </button>
        </div>
      </div>
    </div>
  );
}

function SkillDialog({
  asset,
  content: initial,
  busy,
  onClose,
  onSaved,
  onError,
  setBusy,
}: {
  asset: AssetInfo;
  content: string;
  busy: boolean;
  onClose: () => void;
  onSaved: (mutation: { assets: AssetInfo[]; state: AppState }) => void;
  onError: (msg: string | null) => void;
  setBusy: (v: boolean) => void;
}) {
  const [content, setContent] = useState(initial);
  const [localError, setLocalError] = useState<string | null>(null);

  async function submit() {
    if (!content.trim()) {
      setLocalError("Content is required.");
      return;
    }
    try {
      setBusy(true);
      setLocalError(null);
      onError(null);
      const mutation = await api.updateSkillMd(asset.id, content);
      onSaved(mutation);
    } catch (e) {
      setLocalError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="dialog-backdrop" role="presentation">
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-header">
          <h2>Edit {asset.name}</h2>
          <button
            type="button"
            className="dialog-close"
            aria-label="Close"
            onClick={onClose}
          >
            ×
          </button>
        </div>
        {localError && <p className="error-banner">{localError}</p>}
        <label className="field">
          <span>SKILL.md</span>
          <textarea
            className="text-input text-area"
            value={content}
            onChange={(e) => setContent(e.target.value)}
            rows={12}
            autoFocus
          />
        </label>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={busy}
            onClick={() => void submit()}
          >
            Save
          </button>
        </div>
      </div>
    </div>
  );
}

function isEditableRule(asset: AssetInfo) {
  return asset.kind === "rule" && /\.(md|mdc)$/i.test(asset.relative_path);
}

function RuleDialog({
  mode,
  asset,
  busy,
  onClose,
  onSaved,
  onError,
  setBusy,
}: {
  mode: "add" | "edit";
  asset: AssetInfo | null;
  busy: boolean;
  onClose: () => void;
  onSaved: (next: { assets: AssetInfo[]; state?: AppState }) => void;
  onError: (msg: string | null) => void;
  setBusy: (v: boolean) => void;
}) {
  const [content, setContent] = useState(asset?.detail ?? "");
  const [localError, setLocalError] = useState<string | null>(null);
  const editing = mode === "edit";

  async function submit() {
    if (!content.trim()) {
      setLocalError("Content is required.");
      return;
    }
    try {
      setBusy(true);
      setLocalError(null);
      onError(null);
      if (editing) {
        if (!asset) {
          setLocalError("Rule is missing.");
          return;
        }
        const mutation = await api.updateRule(asset.id, content);
        onSaved(mutation);
      } else {
        const assets = await api.saveRule(content);
        onSaved({ assets });
      }
    } catch (e) {
      setLocalError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
    >
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-header">
          <h2>{editing ? "Edit rule" : "Add rule"}</h2>
          <button
            type="button"
            className="dialog-close"
            aria-label="Close"
            onClick={onClose}
          >
            ×
          </button>
        </div>
        {localError && <p className="error-banner">{localError}</p>}
        <label className="field">
          <span>Content (markdown)</span>
          <textarea
            className="text-input text-area"
            value={content}
            onChange={(e) => setContent(e.target.value)}
            rows={12}
            placeholder="Write the rule body…"
            autoFocus
          />
        </label>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={busy}
            onClick={() => void submit()}
          >
            {editing ? "Save" : "Add"}
          </button>
        </div>
      </div>
    </div>
  );
}

export default App;
