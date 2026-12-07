import { ChevronDown, PackageOpen, RefreshCw } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n";
import type { AssetInfo, AssetKind, AssetToggle, ExternalAsset } from "../types";
import { isLibraryEnabled } from "../types";
import { Badge } from "../ui/badge";
import { IconButton } from "../ui/button";
import { EmptyState } from "../ui/empty";
import { KindIcon } from "../ui/kind-icon";
import { List, ListRow } from "../ui/list";
import { Switch } from "../ui/switch";
import { cn } from "../lib/cn";
import { assetTitle } from "../lib/asset-display";
import { statusNote } from "../lib/status-text";

export function ToggleList({
  assets,
  toggles,
  busy,
  assetKind,
  scope,
  lockedOnIds,
  libraryEnabled,
  onToggle,
  emptyTitle,
  emptyHint,
}: {
  assets: AssetInfo[];
  toggles: Record<string, AssetToggle>;
  busy: boolean;
  assetKind: AssetKind;
  scope: "agent" | "project";
  lockedOnIds?: Set<string>;
  libraryEnabled?: Record<string, boolean> | null;
  onToggle: (assetId: string, enabled: boolean) => void;
  emptyTitle: string;
  emptyHint: string;
}) {
  const { t } = useI18n();
  const visible = assets.filter((asset) => asset.kind === assetKind);

  if (visible.length === 0) {
    return (
      <EmptyState
        icon={<PackageOpen size={16} strokeWidth={1.8} />}
        title={emptyTitle}
        hint={emptyHint}
      />
    );
  }

  return (
    <List className="border-t-0">
      {visible.map((asset) => {
        const toggle = toggles[asset.id];
        const enabled = toggle?.enabled ?? false;
        const status = toggle?.status ?? "off";
        const lockedOff = !isLibraryEnabled(
          { agents: [], projects: [], library_enabled: libraryEnabled },
          asset.id,
        );
        const globalLocked = lockedOnIds?.has(asset.id) ?? false;
        const checked = !lockedOff && (globalLocked || enabled);
        const pending = status === "skipped" && checked;
        const badge = lockedOff ? (
          <Badge>
            {t("status.lockedOff")}
          </Badge>
        ) : globalLocked ? (
          <Badge tone="accent">{t("status.onGlobal")}</Badge>
        ) : status === "skipped" ? (
          <Badge tone="warning">{t("status.skipped")}</Badge>
        ) : status === "error" ? (
          <Badge tone="danger">{t("status.error")}</Badge>
        ) : null;
        const note = statusNote(toggle, t);

        return (
          <ListRow
            key={asset.id}
            leading={<KindIcon kind={asset.kind} className="ml-0.5" />}
            title={assetTitle(asset)}
            subtitle={note}
            subtitleTitle={toggle?.message ?? undefined}
            trailing={
              <>
                {badge}
                <Switch
                  label={assetTitle(asset)}
                  checked={checked}
                  pending={pending}
                  disabled={busy || lockedOff || globalLocked}
                  title={
                    lockedOff
                      ? t("status.lockedOff")
                      : globalLocked
                        ? scope === "project"
                          ? t("project.lockedGlobal")
                          : t("agent.lockedGlobal")
                        : pending
                          ? t("status.skippedHint")
                          : undefined
                  }
                  onCheckedChange={(next) => onToggle(asset.id, next)}
                />
              </>
            }
          />
        );
      })}
    </List>
  );
}

export function ExternalAssets({
  items,
  kind,
  onRefresh,
}: {
  items: ExternalAsset[];
  kind: AssetKind;
  onRefresh: () => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const filtered = items.filter((item) => item.kind === kind);

  return (
    <div className="mt-3 border-t border-line" data-testid="external-assets">
      <div className="flex items-center gap-2 px-4 py-1.5">
        <button
          type="button"
          onClick={() => setOpen((value) => !value)}
          aria-expanded={open}
          className="flex min-w-0 flex-1 items-center gap-1.5 text-xs font-medium text-fg-muted hover:text-fg"
        >
          <ChevronDown
            size={13}
            strokeWidth={2}
            aria-hidden
            className={cn(
              "shrink-0 transition-transform duration-150",
              open ? "rotate-0" : "-rotate-90",
            )}
          />
          <span className="truncate">{t("agent.externalTitle")}</span>
          {filtered.length > 0 && (
            <span className="shrink-0 text-2xs font-normal text-fg-subtle">
              · {filtered.length}
            </span>
          )}
        </button>
        <IconButton
          variant="ghost"
          size="icon"
          label={t("actions.refresh")}
          icon={<RefreshCw size={13} strokeWidth={2} />}
          onClick={onRefresh}
        />
      </div>
      {open && (
        <>
          <p className="px-4 pb-1 text-2xs text-fg-subtle">
            {t("agent.externalHint")}
          </p>
          {filtered.length === 0 ? (
            <p className="px-4 pb-3 text-2xs text-fg-subtle">
              {t("agent.externalEmpty")}
            </p>
          ) : (
            <List className="border-t-0">
              {filtered.map((item) => (
                <ListRow
                  key={`${item.kind}:${item.name}:${item.path}`}
                  interactive={false}
                  leading={<KindIcon kind={item.kind} className="ml-0.5" />}
                  title={item.name}
                  subtitle={item.path}
                  subtitleTitle={item.path}
                />
              ))}
            </List>
          )}
        </>
      )}
    </div>
  );
}
