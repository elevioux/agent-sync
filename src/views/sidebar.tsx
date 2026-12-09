import {
  Copy,
  FolderOpen,
  HardDrive,
  Layers,
  Library,
  Monitor,
  Moon,
  Plus,
  Sun,
  UserRound,
} from "lucide-react";
import { useI18n } from "../i18n";
import { getVersion } from "@tauri-apps/api/app";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { copyText } from "../rules";
import { useTheme, type ThemeMode } from "../theme";
import type { ProjectTarget } from "../types";
import { cn } from "../lib/cn";
import { Menu } from "../ui/menu";
import { toast } from "../ui/toast";

export type ShellView = "library" | "agents" | "projects";

const navItem = [
  "relative flex h-[var(--as-nav-h)] w-full items-center gap-2 rounded-sm px-2 text-left text-sm",
  "text-fg-muted transition-colors duration-150",
  "hover:bg-surface-hover hover:text-fg",
];

function initials(label: string): string {
  return label.replace(/\s+/g, "").slice(0, 2);
}

function SectionLabel({ children }: { children: React.ReactNode }) {
  return (
    <div className="px-2 pt-3 pb-1 text-2xs font-medium tracking-wide text-fg-subtle">
      {children}
    </div>
  );
}

export function Sidebar({
  view,
  onView,
  agents,
  selectedAgentKey,
  onSelectAgent,
  onAddAgent,
  projects,
  selectedProjectId,
  onSelectProject,
  onAddProject,
  repoPath,
}: {
  view: ShellView;
  onView: (view: ShellView) => void;
  agents: { key: string; label: string }[];
  selectedAgentKey: string;
  onSelectAgent: (key: string) => void;
  onAddAgent: () => void;
  projects: ProjectTarget[];
  selectedProjectId: string | null;
  onSelectProject: (id: string) => void;
  onAddProject: () => void;
  repoPath: string;
}) {
  const { t, locale, setLocale } = useI18n();
  const { mode, setMode } = useTheme();

  async function copyRepo() {
    try {
      await copyText(repoPath);
      toast.success(t("nav.copied"));
    } catch {
      toast.error(String(t("agent.copyFailed")));
    }
  }

  /** Support flow: point the user at the log file instead of describing paths. */
  async function openLogs() {
    try {
      const dir = await api.getLogDir();
      if (!dir) throw new Error("no log dir");
      await revealItemInDir(dir);
    } catch {
      toast.error(String(t("nav.logsUnavailable")));
    }
  }

  async function copyDiagnostics() {
    try {
      const [version, platform, logDir] = await Promise.all([
        getVersion(),
        api.getPlatform().catch(() => null),
        api.getLogDir().catch(() => null),
      ]);
      const details = [
        `Agent Sync ${version}`,
        `os=${platform?.os ?? "?"} windows=${platform?.is_windows ?? "?"}`,
        `locale=${locale} theme=${mode}`,
        `logDir=${logDir ?? "unavailable"}`,
      ].join("\n");
      await copyText(details);
      toast.success(t("nav.diagnosticsCopied"));
    } catch {
      toast.error(String(t("agent.copyFailed")));
    }
  }

  const themeIcon =
    mode === "light" ? <Sun size={13} /> : mode === "dark" ? <Moon size={13} /> : <Monitor size={13} />;
  const themeLabel =
    mode === "light"
      ? t("nav.themeLight")
      : mode === "dark"
        ? t("nav.themeDark")
        : t("nav.themeSystem");

  return (
    <aside className="flex h-full w-[var(--as-sidebar-w)] shrink-0 flex-col border-r border-line bg-sidebar">
      <div className="flex h-[var(--as-toolbar-h)] shrink-0 items-center gap-2 px-3">
        <span className="grid size-6 shrink-0 place-items-center rounded-sm bg-accent text-accent-fg">
          <Layers size={14} strokeWidth={2.1} />
        </span>
        <span className="truncate text-sm font-semibold tracking-tight text-fg">
          {t("app.name")}
        </span>
      </div>

      <nav className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        <button
          type="button"
          onClick={() => onView("library")}
          aria-current={view === "library" ? "page" : undefined}
          className={cn(
            navItem,
            view === "library" && "bg-surface font-medium text-fg shadow-sm",
          )}
        >
          {view === "library" && (
            <span className="absolute top-1/2 left-0 h-3.5 w-[2px] -translate-y-1/2 rounded-full bg-accent" />
          )}
          <Library size={14} strokeWidth={1.9} className="shrink-0" />
          <span className="truncate">{t("nav.library")}</span>
        </button>

        <SectionLabel>{t("nav.agents")}</SectionLabel>
        {agents.map((agent) => {
          const active = view === "agents" && agent.key === selectedAgentKey;
          return (
            <button
              key={agent.key}
              type="button"
              onClick={() => onSelectAgent(agent.key)}
              aria-current={active ? "page" : undefined}
              className={cn(
                navItem,
                "mt-0.5",
                active && "bg-surface font-medium text-fg shadow-sm",
              )}
            >
              {active && (
                <span className="absolute top-1/2 left-0 h-3.5 w-[2px] -translate-y-1/2 rounded-full bg-accent" />
              )}
              <span
                aria-hidden
                className={cn(
                  "grid size-[var(--as-avatar-size)] shrink-0 place-items-center rounded-xs text-[9px] font-semibold",
                  active
                    ? "bg-accent-soft text-accent"
                    : "bg-surface-active text-fg-subtle",
                )}
              >
                {initials(agent.label)}
              </span>
              <span className="truncate">{agent.label}</span>
            </button>
          );
        })}
        <button
          type="button"
          onClick={onAddAgent}
          className={cn(navItem, "mt-0.5 text-fg-subtle")}
        >
          <Plus size={14} strokeWidth={2} className="shrink-0" />
          <span className="truncate">{t("nav.addAgent")}</span>
        </button>

        <SectionLabel>{t("nav.projects")}</SectionLabel>
        {projects.map((project) => {
          const active = view === "projects" && project.id === selectedProjectId;
          return (
            <button
              key={project.id}
              type="button"
              onClick={() => onSelectProject(project.id)}
              aria-current={active ? "page" : undefined}
              className={cn(
                navItem,
                "mt-0.5",
                active && "bg-surface font-medium text-fg shadow-sm",
              )}
            >
              {active && (
                <span className="absolute top-1/2 left-0 h-3.5 w-[2px] -translate-y-1/2 rounded-full bg-accent" />
              )}
              <FolderOpen
                size={14}
                strokeWidth={1.9}
                className="shrink-0 text-fg-subtle"
              />
              <span className="truncate">{project.name}</span>
            </button>
          );
        })}
        <button
          type="button"
          onClick={onAddProject}
          className={cn(navItem, "mt-0.5 text-fg-subtle")}
        >
          <Plus size={14} strokeWidth={2} className="shrink-0" />
          <span className="truncate">{t("nav.addProject")}</span>
        </button>
      </nav>

      <div className="border-t border-line px-2 py-1.5">
        <button
          type="button"
          data-testid="repo-path"
          onClick={() => void copyRepo()}
          title={`${repoPath} — ${t("nav.repoCopy")}`}
          className={cn(navItem, "group text-2xs text-fg-subtle")}
        >
          <HardDrive size={13} strokeWidth={1.9} className="shrink-0" />
          <span className="truncate font-mono">{repoPath}</span>
          <Copy
            size={11}
            strokeWidth={2}
            className="ml-auto shrink-0 opacity-0 transition-opacity group-hover:opacity-100"
          />
        </button>
        <Menu
          ariaLabel={t("nav.settings")}
          align="start"
          trigger={
            <button type="button" className={cn(navItem, "text-fg-muted")}>
              <UserRound size={13} strokeWidth={1.9} className="shrink-0" />
              <span className="truncate">{t("nav.settings")}</span>
              <span className="ml-auto flex shrink-0 items-center gap-1 text-2xs text-fg-subtle">
                {themeIcon}
                {themeLabel}
              </span>
            </button>
          }
          items={[
            { heading: t("nav.theme") },
            ...[
              ["system", t("nav.themeSystem")],
              ["light", t("nav.themeLight")],
              ["dark", t("nav.themeDark")],
            ].map(([value, label]) => ({
              label,
              checked: mode === value,
              onSelect: () => setMode(value as ThemeMode),
            })),
            { separator: true as const },
            { heading: t("nav.language") },
            {
              label: "中文",
              checked: locale === "zh",
              onSelect: () => setLocale("zh"),
            },
            {
              label: "English",
              checked: locale === "en",
              onSelect: () => setLocale("en"),
            },
            { separator: true as const },
            { heading: t("nav.diagnostics") },
            {
              label: t("nav.openLogs"),
              onSelect: () => void openLogs(),
            },
            {
              label: t("nav.copyDiagnostics"),
              onSelect: () => void copyDiagnostics(),
            },
          ]}
        />
      </div>
    </aside>
  );
}
