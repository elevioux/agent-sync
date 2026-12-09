import {
  GripVertical,
  MoreHorizontal,
  Pencil,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { useI18n } from "../i18n";
import { orderAssets } from "../rules";
import { assetTitle } from "../lib/asset-display";
import type { AssetInfo, AssetKind } from "../types";
import { isLibraryEnabled } from "../types";
import { ASSET_TABS } from "../types";
import { Badge } from "../ui/badge";
import { Button, IconButton } from "../ui/button";
import { EmptyState } from "../ui/empty";
import { SearchInput } from "../ui/fields";
import { KindIcon } from "../ui/kind-icon";
import { List, ListRow } from "../ui/list";
import { Menu } from "../ui/menu";
import { Modal } from "../ui/dialog";
import { Segmented } from "../ui/segmented";
import { Switch } from "../ui/switch";
import { cn } from "../lib/cn";

export type ImportSummary = {
  imported: string[];
  skipped: string[];
  failed: { name: string; reason: string }[];
};

const emptyKey = {
  skill: { title: "library.emptySkills", hint: "library.emptySkillsHint" },
  mcp: { title: "library.emptyMcp", hint: "library.emptyMcpHint" },
  rule: { title: "library.emptyRules", hint: "library.emptyRulesHint" },
} as const;

export function LibraryView({
  assets,
  loading,
  assetTab,
  onAssetTabChange,
  busy,
  libraryEnabled,
  onRescan,
  onImportSkills,
  onAddMcp,
  onImportMcp,
  onAddRule,
  onToggle,
  onEdit,
  onDelete,
  onReorderRules,
  ruleOrder,
  importSummary,
  importProgress,
  onDismissImport,
}: {
  assets: AssetInfo[];
  /** First load in flight: show a skeleton, never an empty state. */
  loading?: boolean;
  assetTab: AssetKind;
  onAssetTabChange: (kind: AssetKind) => void;
  busy: boolean;
  libraryEnabled?: Record<string, boolean> | null;
  onRescan: () => void;
  onImportSkills: () => void;
  onAddMcp: () => void;
  onImportMcp: () => void;
  onAddRule: () => void;
  onToggle: (assetId: string, enabled: boolean) => void;
  onEdit: (asset: AssetInfo) => void;
  onDelete: (asset: AssetInfo) => void;
  onReorderRules: (fromId: string, toId: string) => void;
  ruleOrder?: string[] | null;
  importSummary: ImportSummary | null;
  importProgress: string | null;
  onDismissImport: () => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [dragOver, setDragOver] = useState<string | null>(null);
  const draggingId = useRef<string | null>(null);
  const dragOverRef = useRef<string | null>(null);

  const listed = useMemo(() => {
    const byKind = assets.filter((asset) => asset.kind === assetTab);
    const ordered =
      assetTab === "rule" ? orderAssets(byKind, ruleOrder) : byKind;
    const needle = query.trim().toLowerCase();
    if (!needle) return ordered;
    return ordered.filter((asset) =>
      `${asset.name} ${asset.detail ?? ""}`.toLowerCase().includes(needle),
    );
  }, [assets, assetTab, ruleOrder, query]);

  const enabledCount = useMemo(
    () =>
      assets.filter(
        (asset) =>
          asset.kind === assetTab &&
          isLibraryEnabled(
            { agents: [], projects: [], library_enabled: libraryEnabled },
            asset.id,
          ),
      ).length,
    [assets, assetTab, libraryEnabled],
  );
  const totalCount = assets.filter((asset) => asset.kind === assetTab).length;

  function startDrag(event: React.PointerEvent, assetId: string) {
    if (busy || event.button !== 0 || draggingId.current) return;
    event.preventDefault();
    draggingId.current = assetId;
    dragOverRef.current = assetId;
    setDragOver(assetId);
    const move = (ev: PointerEvent) => {
      const hit = document.elementFromPoint(ev.clientX, ev.clientY);
      const id = hit?.closest<HTMLElement>("[data-rule-id]")?.dataset.ruleId;
      if (!id) return;
      dragOverRef.current = id;
      setDragOver(id);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      const fromId = draggingId.current;
      const toId = dragOverRef.current;
      draggingId.current = null;
      dragOverRef.current = null;
      setDragOver(null);
      if (fromId && toId) onReorderRules(fromId, toId);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  const primaryAction =
    assetTab === "skill" ? (
      <Button
        variant="primary"
        size="sm"
        disabled={busy}
        onClick={onImportSkills}
      >
        <Plus size={13} strokeWidth={2.2} />
        {t("library.importSkills")}
      </Button>
    ) : assetTab === "mcp" ? (
      <div className="flex items-center gap-1.5">
        <Button size="sm" disabled={busy} onClick={onImportMcp}>
          {t("library.importMcp")}
        </Button>
        <Button variant="primary" size="sm" disabled={busy} onClick={onAddMcp}>
          <Plus size={13} strokeWidth={2.2} />
          {t("library.addMcp")}
        </Button>
      </div>
    ) : (
      <Button variant="primary" size="sm" disabled={busy} onClick={onAddRule}>
        <Plus size={13} strokeWidth={2.2} />
        {t("library.addRule")}
      </Button>
    );

  return (
    <>
      <div className="flex h-[var(--as-toolbar-h)] shrink-0 items-center gap-3 border-b border-line px-4">
        <div className="flex min-w-0 items-baseline gap-2">
          <h1 className="text-base font-semibold text-fg">{t("library.title")}</h1>
          <span className="text-2xs text-fg-subtle">
            {t("library.summary", { on: enabledCount, total: totalCount })}
          </span>
        </div>
        <div className="ml-auto flex items-center gap-1.5">
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder={t("library.searchPlaceholder")}
            className="w-[176px]"
          />
          <IconButton
            variant="ghost"
            label={t("actions.rescan")}
            icon={
              <RefreshCw
                size={14}
                strokeWidth={2}
                className={busy ? "animate-spin" : undefined}
              />
            }
            aria-busy={busy}
            disabled={busy}
            onClick={onRescan}
          />
          <div className="mx-0.5 h-4 w-px bg-line" />
          {primaryAction}
        </div>
      </div>

      <div className="flex h-10 shrink-0 items-center gap-3 border-b border-line px-4">
        <Segmented
          ariaLabel={t("nav.library")}
          value={assetTab}
          onChange={onAssetTabChange}
          options={ASSET_TABS.map((kind) => ({
            value: kind,
            label: t(`tabs.${kind}`),
          }))}
        />
        {assetTab === "rule" && listed.length > 1 && (
          <span className="text-2xs text-fg-subtle">{t("library.orderHint")}</span>
        )}
      </div>

      {importProgress && (
        <div className="flex items-center gap-2 border-b border-line px-4 py-1.5 text-2xs text-fg-muted">
          <RefreshCw size={11} strokeWidth={2} className="animate-spin" />
          {importProgress}
        </div>
      )}

      <div
        className="min-h-0 flex-1 overflow-y-auto"
        aria-busy={loading || undefined}
      >
        {loading ? (
          <div className="border-t-0">
            {Array.from({ length: 5 }).map((_, index) => (
              <div
                key={index}
                className="flex items-center gap-3 border-b border-line px-4 py-3"
              >
                <span className="size-4 shrink-0 animate-pulse rounded-sm bg-line" />
                <span className="h-3 w-40 animate-pulse rounded-sm bg-line" />
              </div>
            ))}
          </div>
        ) : listed.length === 0 ? (
          query.trim() ? (
            <EmptyState
              icon={<KindIcon kind={assetTab} size={16} />}
              title={t("library.searchEmpty")}
            />
          ) : (
            <EmptyState
              icon={<KindIcon kind={assetTab} size={16} />}
              title={t(emptyKey[assetTab].title)}
              hint={t(emptyKey[assetTab].hint)}
            />
          )
        ) : (
          <List className="border-t-0">
            {listed.map((asset) => {
              const enabled = isLibraryEnabled(
                { agents: [], projects: [], library_enabled: libraryEnabled },
                asset.id,
              );
              const isRule = asset.kind === "rule";
              const rowTitle = isRule ? assetTitle(asset) : asset.name;
              const subtitle = isRule
                ? undefined
                : asset.detail?.trim() || undefined;

              return (
                <ListRow
                  key={asset.id}
                  data-rule-id={isRule ? asset.id : undefined}
                  data-drag-over={dragOver === asset.id ? "" : undefined}
                  className={cn(draggingId.current === asset.id && "opacity-60")}
                  onPointerEnter={() => {
                    if (!draggingId.current || !isRule) return;
                    dragOverRef.current = asset.id;
                    setDragOver(asset.id);
                  }}
                  leading={
                    isRule ? (
                      <span
                        role="button"
                        tabIndex={0}
                        aria-label={t("actions.reorder")}
                        aria-roledescription={t("actions.reorder")}
                        onPointerDown={(event) => startDrag(event, asset.id)}
                        onKeyDown={(event) => {
                          if (
                            event.key !== "ArrowUp" &&
                            event.key !== "ArrowDown"
                          ) {
                            return;
                          }
                          event.preventDefault();
                          const index = listed.findIndex(
                            (item) => item.id === asset.id,
                          );
                          const target =
                            listed[
                              event.key === "ArrowUp" ? index - 1 : index + 1
                            ];
                          if (target) onReorderRules(asset.id, target.id);
                        }}
                        className="-ml-1 grid size-6 cursor-grab place-items-center rounded-xs text-fg-subtle hover:bg-surface-active active:cursor-grabbing"
                      >
                        <GripVertical size={14} strokeWidth={1.8} />
                      </span>
                    ) : (
                      <KindIcon kind={asset.kind} />
                    )
                  }
                  title={rowTitle}
                  subtitle={subtitle}
                  subtitleTitle={asset.detail ?? undefined}
                  trailing={
                    <>
                      {asset.kind === "mcp" && asset.auth_type === "bearer" && (
                        <Badge tone="outline">{t("dialog.authBearer")}</Badge>
                      )}
                      <Switch
                        label={asset.name}
                        checked={enabled}
                        disabled={busy}
                        title={t("library.offHint")}
                        onCheckedChange={(next) => onToggle(asset.id, next)}
                      />
                      <div className="ml-0.5 flex items-center">
                        <IconButton
                          variant="ghost"
                          size="icon"
                          label={t("actions.edit")}
                          icon={<Pencil size={13} strokeWidth={1.9} />}
                          disabled={busy}
                          onClick={() => onEdit(asset)}
                        />
                        <Menu
                          ariaLabel={t("actions.more")}
                          trigger={
                            <IconButton
                              variant="ghost"
                              size="icon"
                              label={t("actions.more")}
                              icon={<MoreHorizontal size={14} strokeWidth={2} />}
                              disabled={busy}
                            />
                          }
                          items={[
                            {
                              label: t("actions.delete"),
                              icon: <Trash2 size={13} strokeWidth={1.9} />,
                              tone: "danger",
                              onSelect: () => onDelete(asset),
                            },
                          ]}
                        />
                      </div>
                    </>
                  }
                />
              );
            })}
          </List>
        )}
      </div>

      <Modal
        open={importSummary !== null}
        onOpenChange={(open) => {
          if (!open) onDismissImport();
        }}
        title={t("library.importTitle")}
        footer={
          <Button variant="primary" onClick={onDismissImport}>
            {t("actions.dismiss")}
          </Button>
        }
      >
        <div className="flex flex-wrap gap-1.5">
          <Badge tone="success">
            {t("library.imported", { count: importSummary?.imported.length ?? 0 })}
          </Badge>
          <Badge>
            {t("library.skipped", { count: importSummary?.skipped.length ?? 0 })}
          </Badge>
          <Badge tone={(importSummary?.failed.length ?? 0) > 0 ? "danger" : "neutral"}>
            {t("library.failed", { count: importSummary?.failed.length ?? 0 })}
          </Badge>
        </div>
        {importSummary && importSummary.imported.length > 0 && (
          <p className="mt-2 text-xs text-fg-muted">
            {importSummary.imported.join(", ")}
          </p>
        )}
        {importSummary && importSummary.failed.length > 0 && (
          <ul className="mt-3 space-y-1.5">
            {importSummary.failed.map((item, index) => (
              <li
                key={`${item.name}:${index}`}
                className="rounded-sm bg-danger-soft px-2 py-1.5 text-xs text-danger"
              >
                <span className="font-medium">{item.name}</span>
                <span className="text-danger/80"> — {item.reason}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="mt-3 text-2xs leading-[15px] text-fg-subtle">
          {t("library.importHint")}
        </p>
      </Modal>
    </>
  );
}
