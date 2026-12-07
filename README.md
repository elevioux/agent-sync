# Agent Sync

Desktop app to manage a unified skill / MCP / rule repo and apply assets to Cursor, Claude Code, Codex, and Pi. Assets are written to each agent's global config, and skills/MCP can also be enabled per project without touching the global toggles; rules stay agent-global only. Projects inherit their runtime from the selected folder: Windows paths are native, `\\wsl$\<distro>\...` / `\\wsl.localhost\<distro>\...` paths are WSL. When the matching global agent already has an asset enabled, the project row is read-only and shown as `On globally`. Windows supports WSL runtimes.

## Stack

- Tauri 2 + Rust backend
- React 19 + TypeScript UI
- Tailwind CSS v4 over a token layer (`src/styles/tokens.css`), Radix primitives, lucide icons
- UI copy is bilingual (Chinese / English) with a switchable locale and light/dark/system themes (both persisted in `localStorage`)

## Develop

See [ENV.md](ENV.md). Quick start:

```powershell
npm install
npm run tauri dev
```

Assets live in `~/.agent-sync` (`skills/`, `rules/`, `mcp/`), indexed by `catalog.json`. On first launch the folder is created automatically. App state (added agents and projects, toggles, library switches) lives in the OS app-data directory as `state.json`; it is separate from the library.

Skill import accepts multiple folders at once. Each folder must contain a valid `SKILL.md`: frontmatter with `name` and `description`, a valid lowercase hyphenated name (max 64), and a description up to 1024 characters. Invalid skills are rejected individually and the rest of the batch continues.

If `state.json` cannot be parsed the app refuses to start and leaves the file untouched instead of silently resetting your configuration.

## Automated checks (run before manual UI testing)

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path
npm run check
```

This gate includes:
- TypeScript typecheck
- IPC static contract (`snake_case` commands + `ipcArgs`)
- Frontend unit + **component flow tests** (Vitest + Testing Library: Import skill / Add MCP / Add rule / dual-runtime agents)
- Rust unit + headless apply flows

```powershell
npm run test:component   # React interaction tests only
npm run test:frontend    # all Vitest
npm run test:watch       # Vitest watch mode
npm run test:rust
```

Note: these are component/integration tests with mocked Tauri dialogs/API — not a full Tauri WebDriver E2E. They catch UI wiring bugs (wrong args, missing buttons, broken dialogs) without opening the desktop window.
