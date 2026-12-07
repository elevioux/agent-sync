import {
  ClipboardCopy,
  FileText,
  MoreHorizontal,
  Plus,
  Trash2,
  UserRound,
} from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n";
import { assembleEnabledRules, copyText, ruleViewLabel } from "../rules";
import type {
  AgentTarget,
  AssetInfo,
  AssetKind,
  ExternalAsset,
  RuleFileView,
} from "../types";
import { Badge } from "../ui/badge";
import { Button, IconButton } from "../ui/button";
import { EmptyState } from "../ui/empty";
import { Modal } from "../ui/dialog";
import { Menu } from "../ui/menu";
import { Segmented } from "../ui/segmented";
import { toast } from "../ui/toast";
import { ExternalAssets, ToggleList } from "./toggle-list";
import { ASSET_TABS } from "../types";

export function AgentView({
  agent,
  label,
  runtimeText,
  assets,
  assetTab,
  onAssetTabChange,
  busy,
  libraryEnabled,
  ruleOrder,
  onToggle,
  onRemove,
  onAddAgent,
  externalAssets,
  externalError,
  onRefreshExternal,
  loadRuleFile,
  targetLoading,
}: {
  agent: AgentTarget | null;
  label: string;
  runtimeText: string;
  assets: AssetInfo[];
  assetTab: AssetKind;
  onAssetTabChange: (kind: AssetKind) => void;
  busy: boolean;
  libraryEnabled?: Record<string, boolean> | null;
  ruleOrder?: string[] | null;
  onToggle: (assetId: string, enabled: boolean) => void;
  onRemove: () => void;
  onAddAgent: () => void;
  externalAssets: ExternalAsset[];
  externalError: string | null;
  onRefreshExternal: () => void;
  loadRuleFile: () => Promise<RuleFileView>;
  targetLoading: boolean;
}) {
  const { t } = useI18n();
  const [ruleFile, setRuleFile] = useState<RuleFileView | null>(null);
  const [ruleFileError, setRuleFileError] = useState<string | null>(null);
  const [ruleFileOpen, setRuleFileOpen] = useState(false);

  if (!agent) {
    return (
      <>
        <div className="flex h-[var(--as-toolbar-h)] shrink-0 items-center border-b border-line px-4">
          <h1 className="text-base font-semibold text-fg">{t("nav.agents")}</h1>
        </div>
        <EmptyState
          icon={<UserRound size={16} strokeWidth={1.8} />}
          title={t("agent.empty")}
          hint={t("agent.emptyHint")}
          action={
            <Button variant="primary" onClick={onAddAgent}>
              <Plus size={14} strokeWidth={2.2} />
              {t("agent.addAgent")}
            </Button>
          }
        />
      </>
    );
  }

  const visibleIds = new Set(
    assets.filter((asset) => asset.kind === assetTab).map((asset) => asset.id),
  );
  const on = Object.entries(agent.toggles).filter(
    ([id, toggle]) => visibleIds.has(id) && toggle.status === "on",
  ).length;
  const skipped = Object.entries(agent.toggles).filter(
    ([id, toggle]) => visibleIds.has(id) && toggle.status === "skipped",
  ).length;
  const viewLabel = assetTab === "rule" ? ruleViewLabel(agent.kind) : null;  const showCopy = agent.kind === "cursor" && assetTab === "rule";
  const hint =
    assetTab === "skill"
      ? t("agent.skillsHint")
      : assetTab === "mcp"
        ? t("agent.mcpHint")
        : agent.kind === "cursor"
          ? t("agent.rulesHintCursor")
          : agent.kind === "codex"
            ? t("agent.rulesHintCodex")
            : agent.kind === "claude"
              ? t("agent.rulesHintClaude")
              : t("agent.rulesHintPi");

  async function openRuleFile() {
    try {
      setRuleFileError(null);
      setRuleFile(await loadRuleFile());
      setRuleFileOpen(true);
    } catch (e) {
      setRuleFile(null);
      setRuleFileError(String(e));
      setRuleFileOpen(true);
    }
  }

  async function copyMerged(toggles: AgentTarget["toggles"]) {
    const text = assembleEnabledRules(assets, toggles, ruleOrder);
    if (!text) {
      toast.error(t("agent.copyEmpty"));
      return;
    }
    try {
      await copyText(text);
      toast.success(t("agent.copyDone"));
    } catch {
      toast.error(t("agent.copyFailed"));
    }
  }

  return (
    <>
      <div className="flex h-[var(--as-toolbar-h)] shrink-0 items-center gap-2.5 border-b border-line px-4">
        <h1 className="min-w-0 truncate text-base font-semibold text-fg">
          {label}
        </h1>
        <Badge tone="outline">{runtimeText}</Badge>
        <span className="text-2xs text-fg-subtle">
          {skipped > 0
            ? t("agent.summarySkipped", { on, skipped })
            : t("agent.summary", { on })}
        </span>
        <div className="ml-auto flex items-center gap-1.5">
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
      </div>

      <div className="flex h-10 shrink-0 items-center gap-2 border-b border-line px-4">
        <Segmented
          ariaLabel={label}
          value={assetTab}
          onChange={onAssetTabChange}
          options={ASSET_TABS.map((kind) => ({
            value: kind,
            label: t(`tabs.${kind}`),
          }))}
        />
        <span
          className="min-w-0 truncate text-2xs text-fg-subtle"
          title={hint}
        >
          {hint}
        </span>
        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          {viewLabel && (
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onClick={() => void openRuleFile()}
            >
              <FileText size={13} strokeWidth={1.9} />
              {t("actions.viewFile")}
            </Button>
          )}
          {showCopy && (
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onClick={() => void copyMerged(agent.toggles)}
            >
              <ClipboardCopy size={13} strokeWidth={1.9} />
              {t("agent.copyForUserRules")}
            </Button>
          )}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        {targetLoading ? (
          <p className="px-4 py-6 text-xs text-fg-muted">{t("status.loading")}…</p>
        ) : (
          <>
            <ToggleList
              assets={assets}
              toggles={agent.toggles}
              busy={busy}
              assetKind={assetTab}
              scope="agent"
              libraryEnabled={libraryEnabled}
              onToggle={onToggle}
              emptyTitle={t(
                assetTab === "skill"
                  ? "library.emptySkills"
                  : assetTab === "mcp"
                    ? "library.emptyMcp"
                    : "library.emptyRules"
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
          </>
        )}
      </div>

      <Modal
        open={ruleFileOpen}
        onOpenChange={setRuleFileOpen}
        title={viewLabel ?? t("actions.viewFile")}
        size="lg"
        footer={
          <Button onClick={() => setRuleFileOpen(false)}>
            {t("actions.close")}
          </Button>
        }
      >
        {ruleFileError && <p className="text-xs text-danger">{ruleFileError}</p>}
        {ruleFile && (
          <>
            <p className="mb-2 font-mono text-2xs break-all text-fg-subtle">
              {ruleFile.path}
            </p>
            {ruleFile.content == null ? (
              <p className="text-xs text-fg-muted">{t("dialog.notWrittenYet")}</p>
            ) : (
              <pre className="max-h-[52vh] overflow-auto rounded-sm border border-line bg-bg p-3 font-mono text-xs leading-[18px] whitespace-pre-wrap">
                {ruleFile.content}
              </pre>
            )}
          </>
        )}
      </Modal>
    </>
  );
}
