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

| Command | What runs | App state |
|---|---|---|
| `npm run dev` | Vite only — open http://localhost:1420 in a browser. No Tauri shell, so every IPC call fails. | none |
| `npm run tauri dev` | The real desktop app (debug build + Vite). | `com.elevioux.agent-sync` — **shared with the installed release**, so both instances overwrite each other's `state.json` |
| `npm run dev:isolated` | Same app, but `--config src-tauri/tauri.dev.conf.json` overrides the identifier to `com.elevioux.agent-sync.dev`. | its own `state.json` and WebView2 cache, safe to run next to the installed release |

All three read the same asset library (`~/.agent-sync`). To start the isolated dev instance with a copy of your current setup:

```powershell
Copy-Item "$env:APPDATA\com.elevioux.agent-sync\state.json" "$env:APPDATA\com.elevioux.agent-sync.dev\state.json" -Force
```

Assets live in `~/.agent-sync` (`skills/`, `rules/`, `mcp/`), indexed by `catalog.json`. On first launch the folder is created automatically. App state (added agents and projects, toggles, library switches) lives in the OS app-data directory as `state.json`; it is separate from the library.

Skill import accepts multiple folders at once. Each folder must contain a valid `SKILL.md`: frontmatter with `name` and `description`, a valid lowercase hyphenated name (max 64), and a description up to 1024 characters. Invalid skills are rejected individually and the rest of the batch continues.

If `state.json` cannot be parsed the app refuses to start and leaves the file untouched instead of silently resetting your configuration.

## Release

Pushing a `v*` tag builds the Windows installers on CI and opens a **draft** release.

1. Bump the version everywhere with one command:

   ```powershell
   npm run version:set 0.1.1
   ```

   It rewrites `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` and `src-tauri/tauri.conf.json`. Commit the result — the release job fails if the pushed tag, `package.json`, `Cargo.toml` and `tauri.conf.json` disagree.
2. Commit, then push the tag:

   ```powershell
   git commit -am "release: v0.1.1"
   git push
   git tag v0.1.1
   git push origin v0.1.1
   ```

3. `Release` runs `verify` first — the same gate as CI (`.github/workflows/check.yml`, i.e. `npm run check`) — and only then builds `nsis` + `msi` and creates the draft. A failing check means no installers are built. Download the installer, install it once, then publish the release.
4. To rebuild an existing tag, run the `Release` workflow manually with the tag as input. The installers are also kept as a workflow artifact for 30 days.

No repository setting change is needed: the workflow declares its own `contents: write` permission for the build job only. If your organization restricts workflow permissions to read-only, allow writes for this workflow.

### Local build

```powershell
npm run tauri build
```

Artifacts:

- `src-tauri/target/release/bundle/nsis/Agent Sync_<version>_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/Agent Sync_<version>_x64_en-US.msi`

### Signing and updates

Releases are unsigned. Windows SmartScreen may show "Windows protected your PC" on the first download — **More info → Run anyway**. Reputation is tracked per file hash, so a version stops warning once enough people have run it, and unsigned builds start from zero on every new version. See [SmartScreen reputation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).

Automatic updates are not wired up; users install new versions manually.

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
