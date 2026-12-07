import { FolderOpen, MoreHorizontal, Plus, Trash2, UserRound } from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AgentKind,
  AssetInfo,
  AssetKind,
  AssetToggle,
  ExternalAsset,
  ProjectTarget,
} from "../types";
import { AGENT_LABELS } from "../types";
import { Badge } from "../ui/badge";
import { Button, IconButton } from "../ui/button";
import { EmptyState } from "../ui/empty";
import { Select } from "../ui/fields";
import { Menu } from "../ui/menu";
import { Segmented } from "../ui/segmented";
import { ExternalAssets, ToggleList } from "./toggle-list";

export function ProjectView({
  project,
  runtimeText,
  agentOptions,
  selectedKind,
  onSelectKind,
  assets,
  assetTab,
  onAssetTabChange,
  busy,
  libraryEnabled,
  toggles,
  lockedOnIds,
  onToggle,
  onAddProject,
  onAddAgent,
  onRemove,
  externalAssets,
  externalError,
  onRefreshExternal,
}: {
  project: ProjectTarget | null;
  runtimeText: string;
  agentOptions: { kind: AgentKind; label: string }[];
  selectedKind: AgentKind | null;
  onSelectKind: (kind: AgentKind) => void;
  assets: AssetInfo[];
  assetTab: AssetKind;
  onAssetTabChange: (kind: AssetKind) => void;
  busy: boolean;
  libraryEnabled?: Record<string, boolean> | null;
  toggles: Record<string, AssetToggle>;
  lockedOnIds: Set<string>;
  onToggle: (assetId: string, enabled: boolean) => void;
  onAddProject: () => void;
  onAddAgent: () => void;
  onRemove: () => void;
  externalAssets: ExternalAsset[];
  externalError: string | null;
  onRefreshExternal: () => void;
}) {
  const { t } = useI18n();

  if (!project) {
    return (
      <>
        <div className="flex h-[var(--as-toolbar-h)] shrink-0 items-center border-b border-line px-4">
          <h1 className="text-base font-semibold text-fg">{t("nav.projects")}</h1>
        </div>
        <EmptyState
          icon={<FolderOpen size={16} strokeWidth={1.8} />}
          title={t("project.empty")}
          hint={t("project.emptyHint")}
          action={
            <Button variant="primary" onClick={onAddProject}>
              <Plus size={14} strokeWidth={2.2} />
              {t("project.addProject")}
            </Button>
          }
        />
      </>
    );
  }

  const visibleIds = new Set(
    assets.filter((asset) => asset.kind === assetTab).map((asset) => asset.id),
  );
  const on = Object.entries(toggles).filter(
    ([id, toggle]) => visibleIds.has(id) && toggle.status === "on",
  ).length;
  const hint =
    assetTab === "skill" ? t("project.skillsHint") : t("project.mcpHint");

  return (
    <>
      <div className="flex h-[var(--as-toolbar-h)] shrink-0 items-center gap-2.5 border-b border-line px-4">
        <h1 className="max-w-[34%] shrink-0 truncate text-base font-semibold text-fg">
          {project.name}
        </h1>
        <Badge tone="outline">{runtimeText}</Badge>
        <span className="shrink-0 text-2xs text-fg-subtle">
          {t("project.summary", { on })}
        </span>
        <p
          className="min-w-0 flex-1 truncate font-mono text-2xs text-fg-subtle"
          title={project.path}
        >
          {project.path}
        </p>
        <Menu
          ariaLabel={t("actions.more")}
          trigger={
            <IconButton
              variant="ghost"
              label={t("actions.more")}
              icon={<MoreHorizontal size={15} strokeWidth={2} />}
              disabled={busy}
            />
          }
          items={[
            {
              label: t("actions.remove"),
              icon: <Trash2 size={13} strokeWidth={1.9} />,
              tone: "danger",
              onSelect: onRemove,
            },
          ]}
        />
      </div>

      {agentOptions.length === 0 || !selectedKind ? (
        <EmptyState
          icon={<UserRound size={16} strokeWidth={1.8} />}
          title={t("project.noAgent")}
          hint={t("project.noAgentHint")}
          action={
            <Button variant="primary" onClick={onAddAgent}>
              <Plus size={14} strokeWidth={2.2} />
              {t("agent.addAgent")}
            </Button>
          }
        />
      ) : (
        <>
          <div className="flex h-10 shrink-0 items-center gap-2 border-b border-line px-4">
            <Segmented
              ariaLabel={project.name}
              value={assetTab}
              onChange={onAssetTabChange}
              options={[
                { value: "skill" as const, label: t("tabs.skill") },
                { value: "mcp" as const, label: t("tabs.mcp") },
              ]}
            />
            <span
              className="min-w-0 truncate text-2xs text-fg-subtle"
              title={hint}
            >
              {hint}
            </span>
            <div className="ml-auto flex shrink-0 items-center gap-1.5">
              <span className="text-2xs text-fg-subtle">
                {t("project.agentLabel")}
              </span>
              <Select
                aria-label={t("project.agentLabel")}
                value={selectedKind}
                onChange={(event) =>
                  onSelectKind(event.target.value as AgentKind)
                }
                className="h-[26px] w-auto min-w-[104px] text-xs"
              >
                {agentOptions.map((option) => (
                  <option key={option.kind} value={option.kind}>
                    {AGENT_LABELS[option.kind]}
                  </option>
                ))}
              </Select>
            </div>
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto">
            <ToggleList
              assets={assets}
              toggles={toggles}
              busy={busy}
              assetKind={assetTab}
              scope="project"
              lockedOnIds={lockedOnIds}
              libraryEnabled={libraryEnabled}
              onToggle={onToggle}
              emptyTitle={t(
                assetTab === "skill" ? "library.emptySkills" : "library.emptyMcp"
              )}
              emptyHint={t("agent.emptyAssetsHint")}
            />
            {externalError && (
              <p className="px-4 py-2 text-xs text-danger">{externalError}</p>
            )}
            <ExternalAssets
              items={externalAssets}
              kind={assetTab}
              onRefresh={onRefreshExternal}
            />
          </div>
        </>
      )}
    </>
  );
}
