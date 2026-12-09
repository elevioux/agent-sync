import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { confirm, open } from "@tauri-apps/plugin-dialog";
import { X } from "lucide-react";
import { api } from "./api";
import { moveRule } from "./rules";
import { I18nProvider, useI18n } from "./i18n";
import { describeError, log } from "./log";
import { ThemeProvider } from "./theme";
import { ToastHost, toast } from "./ui/toast";
import { Sidebar, type ShellView } from "./views/sidebar";
import { LibraryView, type ImportSummary } from "./views/library-view";
import { AgentView } from "./views/agent-view";
import { ProjectView } from "./views/project-view";
import { AddAgentsDialog } from "./dialogs/add-agents-dialog";
import { AddProjectDialog } from "./dialogs/add-project-dialog";
import { McpDialog } from "./dialogs/mcp-dialog";
import { SkillDialog } from "./dialogs/skill-dialog";
import { RuleDialog } from "./dialogs/rule-dialog";
import {
  agentTargetLabel,
  AGENT_LABELS,
  buildAgentRuntimeOptions,
  parseTargetOptionKey,
  runtimeKey,
  runtimeLabel,
  targetOptionKey,
  type AgentKind,
  type AppState,
  type AssetInfo,
  type AssetKind,
  type ExternalAsset,
  type McpManifest,
  type PlatformInfo,
} from "./types";
import "./styles/app.css";

function AppShell() {
  const { t } = useI18n();
  const [view, setView] = useState<ShellView>("library");
  const [platform, setPlatform] = useState<PlatformInfo | null>(null);
  const [distros, setDistros] = useState<string[]>([]);
  // WSL enumeration is deferred to the first "add agent" click: a cold wsl.exe
  // took seconds and, while `get_platform` probed it, froze the first screen.
  const [distrosRequested, setDistrosRequested] = useState(false);
  const [state, setState] = useState<AppState>({ agents: [], projects: [] });
  const [loaded, setLoaded] = useState(false);
  const [assets, setAssets] = useState<AssetInfo[]>([]);
  const [assetTab, setAssetTab] = useState<AssetKind>("skill");
  const [projectAssetTab, setProjectAssetTab] = useState<AssetKind>("skill");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [importProgress, setImportProgress] = useState<string | null>(null);
  const [importSummary, setImportSummary] = useState<ImportSummary | null>(null);
  const [selectedAgentKey, setSelectedAgentKey] = useState("cursor:native");
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(null);
  const [projectAgentById, setProjectAgentById] = useState<
    Record<string, AgentKind>
  >({});
  const [addProjectOpen, setAddProjectOpen] = useState(false);
  const [addAgentsOpen, setAddAgentsOpen] = useState(false);
  const [mcpDialog, setMcpDialog] = useState<
    null | { mode: "add" } | { mode: "edit"; assetId: string; initial: McpManifest }
  >(null);
  const [ruleDialog, setRuleDialog] = useState<
    null | { mode: "add" } | { mode: "edit"; asset: AssetInfo }
  >(null);
  const [skillDialog, setSkillDialog] = useState<null | {
    asset: AssetInfo;
    content: string;
  }>(null);
  const [externalAssets, setExternalAssets] = useState<ExternalAsset[]>([]);
  const [externalError, setExternalError] = useState<string | null>(null);  const [targetLoading, setTargetLoading] = useState(false);
  const toggleLock = useRef(false);

  const refreshAssets = useCallback(async () => {
    setAssets(await api.scanAssets());
  }, []);

  const bootstrap = useCallback(async () => {
    try {
      setError(null);
      // Only what the first screen needs is awaited: the asset list. WSL
      // discovery spawns `wsl.exe` (seconds on a cold service) and only feeds
      // the add-agent dialog, so it must not hold up the library.
      const [appState, nextAssets] = await Promise.all([
        api.getState(),
        api.scanAssets(),
      ]);
      setState(appState);
      setAssets(nextAssets);
      if (appState.projects[0]) setSelectedProjectId(appState.projects[0].id);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoaded(true);
    }
    void api
      .getPlatform()
      .then(setPlatform)
      .catch((error) => log.warn(`platform probe failed: ${describeError(error)}`));
  }, []);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  const openAddAgents = useCallback(() => {
    setAddAgentsOpen(true);
    if (!platform?.is_windows || distrosRequested) return;
    setDistrosRequested(true);
    void api
      .listWslDistros()
      .then(setDistros)
      .catch((error) =>
        // No WSL is a normal setup, not an error the user must act on.
        log.warn(`wsl distros unavailable: ${describeError(error)}`),
      );
  }, [platform?.is_windows, distrosRequested]);

  const selectedAgent = useMemo(() => {
    try {
      const { kind, runtime } = parseTargetOptionKey(selectedAgentKey);
      return (
        state.agents.find(
          (agent) =>
            agent.kind === kind &&
            ((runtime.type === "native" && agent.runtime.type === "native") ||
              (runtime.type === "wsl" &&
                agent.runtime.type === "wsl" &&
                agent.runtime.distro === runtime.distro)),
        ) ?? state.agents[0]
      );
    } catch {
      return state.agents[0];
    }
  }, [state.agents, selectedAgentKey]);

  const selectedProject = useMemo(
    () =>
      state.projects.find((project) => project.id === selectedProjectId) ??
      state.projects[0],
    [state.projects, selectedProjectId],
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
        (option) =>
          !addedAgentOptions.some((added) => added.key === option.key),
      ),
    [targetOptions, addedAgentOptions],
  );

  const projectAgentOptions = useMemo(() => {
    const seen = new Set<AgentKind>();
    const options: { kind: AgentKind; label: string }[] = [];
    for (const agent of state.agents) {
      if (
        selectedProject &&
        runtimeKey(agent.runtime) !== runtimeKey(selectedProject.runtime)
      ) {
        continue;
      }
      if (seen.has(agent.kind)) continue;
      seen.add(agent.kind);
      options.push({
        kind: agent.kind,
        label: agentTargetLabel(agent.kind, agent.runtime, 1),
      });
    }
    return options;
  }, [state.agents, selectedProject]);

  const rememberedProjectKind = selectedProject
    ? projectAgentById[selectedProject.id]
    : undefined;
  const selectedProjectKind =
    (rememberedProjectKind &&
    projectAgentOptions.some((option) => option.kind === rememberedProjectKind)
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
  const projectGlobalAgent = useMemo(() => {
    if (!selectedProject || !selectedProjectKind) return undefined;
    return state.agents.find(
      (agent) =>
        agent.kind === selectedProjectKind &&
        runtimeKey(agent.runtime) === runtimeKey(selectedProject.runtime),
    );
  }, [state.agents, selectedProject, selectedProjectKind]);
  const globalLockedIds = useMemo(
    () =>
      new Set(
        Object.entries(projectGlobalAgent?.toggles ?? {})
          .filter(([, toggle]) => toggle.enabled)
          .map(([assetId]) => assetId),
      ),
    [projectGlobalAgent],
  );

  // Identity only. Toggle updates replace the agent object but must not refetch:
  // refetch sets loading and unmounts the list, which jumps scroll to the top.
  const refreshExternal = useCallback(async () => {
    try {
      setExternalError(null);
      if (view === "agents" && selectedAgent) {
        setExternalAssets(
          await api.listExternalAssets("agent", selectedAgent.id),
        );
        return;
      }
      if (view === "projects" && selectedProject && selectedProjectKind) {
        setExternalAssets(
          await api.listExternalAssets(
            "project",
            selectedProject.id,
            selectedProjectKind,
          ),
        );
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
    setProjectAgentById((previous) => ({
      ...previous,
      [selectedProject.id]: kind,
    }));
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
      const selected = await open({ multiple: true, directory: true });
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
            t("library.importing", {
              index: index + 1,
              total: paths.length,
              name,
            }),
          );
          try {
            await api.importSkill(path, false);
            imported.push(name);
          } catch (e) {
            const message = String(e);
            if (message.includes("already exists")) {
              const replace = await confirm(
                t("errors.replaceSkill", { message }),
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
              failed.push({ name, reason: message });
            }
          }
        }

        await refreshAssets();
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
        filters: [{ name: "MCP JSON / Codex TOML", extensions: ["json", "toml"] }],
      });
      if (!selected || Array.isArray(selected)) return;
      setBusy(true);
      try {
        setAssets(await api.importMcp(selected, false));
        setAssetTab("mcp");
      } catch (e) {
        const message = String(e);
        if (message.includes("already exists")) {
          const replace = await confirm(t("errors.replaceMcp", { message }));
          if (replace) {
            setAssets(await api.importMcp(selected, true));
            setAssetTab("mcp");
          }
        } else {
          setError(message);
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
      setState(
        await api.toggleAsset({
          scope: "agent",
          target_id: selectedAgent.id,
          asset_id: assetId,
          enabled,
        }),
      );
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
      setState(
        await api.toggleAsset({
          scope: "project",
          target_id: selectedProject.id,
          agent_kind: selectedProjectKind,
          asset_id: assetId,
          enabled,
        }),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      toggleLock.current = false;
      setBusy(false);
    }
  }

  async function onReorderRules(fromId: string, toId: string) {
    const ids = assets
      .filter((asset) => asset.kind === "rule")
      .map((asset) => asset.id);
    const nextIds = moveRule(ids, fromId, toId);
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
      setSkillDialog({ asset, content: await api.getSkillMd(asset.id) });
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
      setMcpDialog({
        mode: "edit",
        assetId: asset.id,
        initial: await api.getMcp(asset.id),
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  function onEditAsset(asset: AssetInfo) {
    if (asset.kind === "skill") void openEditSkill(asset);
    else if (asset.kind === "mcp") void openEditMcp(asset);
    else setRuleDialog({ mode: "edit", asset });
  }

  async function onLibraryDelete(asset: AssetInfo) {
    if (!(await confirm(t("library.deleteConfirm", { name: asset.name })))) return;
    try {
      setBusy(true);
      setError(null);
      const mutation = await api.deleteLibraryAsset(asset.id);
      setAssets(mutation.assets);
      setState(mutation.state);
      toast.success(t("toast.deleted"));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onRemoveAgent() {
    if (!selectedAgent) return;
    const wslCount = new Set(
      state.agents.flatMap((agent) =>
        agent.runtime.type === "wsl" ? [agent.runtime.distro] : [],
      ),
    ).size;
    const label = agentTargetLabel(
      selectedAgent.kind,
      selectedAgent.runtime,
      wslCount,
    );
    if (!(await confirm(t("agent.removeConfirm", { name: label })))) return;
    const removedId = selectedAgent.id;
    try {
      const next = await api.removeAgent(removedId);
      setState(next);
      const stillThere = next.agents.some((agent) => agent.id === removedId);
      if (stillThere) return;
      const fallback = next.agents[0];
      if (fallback) {
        setSelectedAgentKey(targetOptionKey(fallback.kind, fallback.runtime));
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function onRemoveProject() {
    if (!selectedProject) return;
    if (
      !(await confirm(
        t("project.removeConfirm", { name: selectedProject.name }),
      ))
    ) {
      return;
    }
    try {
      const next = await api.removeProject(selectedProject.id);
      setState(next);
      setSelectedProjectId(next.projects[0]?.id ?? null);
    } catch (e) {
      setError(String(e));
    }
  }

  const agentLabelText = selectedAgent
    ? AGENT_LABELS[selectedAgent.kind]
    : t("nav.agents");

  return (
    <div className="flex h-full overflow-hidden bg-bg text-fg">
      <Sidebar
        view={view}
        onView={setView}
        agents={addedAgentOptions.map(({ key, label }) => ({ key, label }))}
        selectedAgentKey={
          selectedAgent
            ? targetOptionKey(selectedAgent.kind, selectedAgent.runtime)
            : selectedAgentKey
        }
        onSelectAgent={onSelectAgentTarget}
        onAddAgent={openAddAgents}
        projects={state.projects}
        selectedProjectId={selectedProject?.id ?? null}
        onSelectProject={(id) => {
          setSelectedProjectId(id);
          setView("projects");
        }}
        onAddProject={() => setAddProjectOpen(true)}
        repoPath={state.unified_repo ?? "~/.agent-sync"}
      />

      <main className="flex min-w-0 flex-1 flex-col">
        {error && (
          <div
            role="alert"
            className="flex items-start gap-2 border-b border-danger-line bg-danger-soft px-4 py-1.5 text-xs text-danger"
          >
            <span className="min-w-0 flex-1 break-words">{error}</span>
            <button
              type="button"
              aria-label={t("actions.dismiss")}
              onClick={() => setError(null)}
              className="mt-px shrink-0 rounded-xs p-0.5 hover:bg-danger/10"
            >
              <X size={12} strokeWidth={2.2} />
            </button>
          </div>
        )}

        {view === "library" && (
          <LibraryView
            assets={assets}
            loading={!loaded}
            assetTab={assetTab}
            onAssetTabChange={setAssetTab}
            busy={busy}
            libraryEnabled={state.library_enabled}
            onRescan={() => void rescan()}
            onImportSkills={() => void importSkill()}
            onAddMcp={() => setMcpDialog({ mode: "add" })}
            onImportMcp={() => void importMcpFile()}
            onAddRule={() => setRuleDialog({ mode: "add" })}
            onToggle={(assetId, enabled) =>
              void onLibraryToggle(assetId, enabled)
            }
            onEdit={onEditAsset}
            onDelete={(asset) => void onLibraryDelete(asset)}
            onReorderRules={(fromId, toId) => void onReorderRules(fromId, toId)}
            ruleOrder={state.rule_order}
            importSummary={importSummary}
            importProgress={importProgress}
            onDismissImport={() => setImportSummary(null)}
          />
        )}

        {view === "agents" && (
          <AgentView
            agent={selectedAgent ?? null}
            label={agentLabelText}
            runtimeText={
              selectedAgent ? runtimeLabel(selectedAgent.runtime) : ""
            }
            assets={assets}
            assetTab={assetTab}
            onAssetTabChange={setAssetTab}
            busy={busy}
            libraryEnabled={state.library_enabled}
            ruleOrder={state.rule_order}
            onToggle={(assetId, enabled) => void onToggleAgent(assetId, enabled)}
            onRemove={() => void onRemoveAgent()}
            onAddAgent={openAddAgents}
            externalAssets={externalAssets}
            externalError={externalError}
            onRefreshExternal={() => void refreshExternal()}
            targetLoading={targetLoading}
            loadRuleFile={() => {
              if (!selectedAgent) {
                return Promise.reject(new Error("No agent selected"));
              }
              return api.readMergedRule({
                scope: "agent",
                target_id: selectedAgent.id,
              });
            }}
          />
        )}

        {view === "projects" && (
          <ProjectView
            project={selectedProject ?? null}
            runtimeText={
              selectedProject ? runtimeLabel(selectedProject.runtime) : ""
            }
            agentOptions={projectAgentOptions}
            selectedKind={selectedProjectKind}
            onSelectKind={onSelectProjectTarget}
            assets={assets}
            assetTab={projectAssetTab}
            onAssetTabChange={setProjectAssetTab}
            busy={busy}
            libraryEnabled={state.library_enabled}
            toggles={projectToggles}
            lockedOnIds={globalLockedIds}
            onToggle={(assetId, enabled) =>
              void onToggleProject(assetId, enabled)
            }
            onAddProject={() => setAddProjectOpen(true)}
            onAddAgent={openAddAgents}
            onRemove={() => void onRemoveProject()}
            externalAssets={externalAssets}
            externalError={externalError}
            onRefreshExternal={() => void refreshExternal()}
          />
        )}
      </main>

      {addAgentsOpen && (
        <AddAgentsDialog
          options={agentsAvailableToAdd}
          busy={busy}
          onClose={() => setAddAgentsOpen(false)}
          onAdd={async (picked) => {
            const next = await api.addAgents(
              picked.map((option) => ({
                kind: option.kind,
                runtime: option.runtime,
              })),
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
            toast.success(t("toast.saved"));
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
            toast.success(t("toast.saved"));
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
            toast.success(t("toast.saved"));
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
  return parts[parts.length - 1] || trimmed;
}

function App() {
  return (
    <ThemeProvider>
      <I18nProvider>
        <AppShell />
        <ToastHost />
      </I18nProvider>
    </ThemeProvider>
  );
}

export default App;
