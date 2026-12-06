# Agent Sync

Desktop app to manage a unified skill / MCP / rule repo and apply assets to Cursor, Claude Code, Codex, and Pi. Assets are written to each agent's global config; project pages list skills and MCP already present in the project folder as read-only. Windows supports WSL runtimes.

## Stack

- Tauri 2 + Rust backend
- React + TypeScript UI

## Develop

See [ENV.md](ENV.md). Quick start:

```powershell
npm install
npm run tauri dev
```

Assets live in `~/.agent-sync` (`skills/`, `rules/`, `mcp/`), indexed by `catalog.json`. On first launch the folder is created automatically. App state (added agents and projects, toggles, library switches) lives in the OS app-data directory as `state.json`; it is separate from the library.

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
