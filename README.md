# Framekit

Framekit is a desktop app for making videos with the coding agent you already use. Connect OpenCode, Claude Code, Google Antigravity or Codex, describe the video you want, and review the result with a player, timeline, templates, music and voiceover tools, and MP4 export. Projects are folders on your computer, and your agent credentials stay with your agent.

![Framekit workspace](docs/snapshots/ui-fixes/dock-empty-dark-1440x900.png)

## Features

- **Bring your own coding agent** - connect OpenCode, Claude Code, Google Antigravity or Codex, pick a model, and approve tool actions as they happen.
- **Project library** - create empty projects or start from one of four bundled templates with a typed form.
- **Preview and playback** - draft previews render in the background; step frames, change speed, loop, fit and go fullscreen.
- **Timeline editing** - move, trim, snap, mute, hide, lock, reorder and delete clips, with undo and redo.
- **Live preview** - optional live frames while you scrub or play, with automatic fallback to the rendered preview.
- **Music and audio** - import files up to 50 MB, use bundled loops, adjust volume, mute and trim clips, and replace music sources.
- **Local voiceovers** - one-click install of the Kokoro voice model, 28 English voices, speed control, previews and voiceover clips.
- **Agent context** - selected clips, playhead position, project facts, template values, music and voiceovers are shared with the agent.
- **Local-first** - no account, no cloud render queue and no telemetry. Logs redact emails and token-like values.

## Requirements

- **Desktop:** macOS 13+ (Apple Silicon or Intel), Windows 10/11 x64, or Linux x64/arm64.
- **Coding agent:** OpenCode, Claude Code, Google Antigravity or Codex installed for your user. Framekit does not bundle agent tools or API keys.
- **Disk space:** for the app plus on-demand downloads of the video engine components (Chrome headless shell and FFmpeg/FFprobe) and the optional voice model.
- No system FFmpeg or Python installation is required.

## Install

### Download

Download the installer for your platform from the [Download page](https://framekit.ankur.codes/download) or the [GitHub releases](https://github.com/Ankur02Sarkar/Frame-Kit/releases) page.

- **macOS:** `.dmg` or `.zip` app archive. Unsigned builds need the standard "Open Anyway" approval in System Settings > Privacy & Security.
- **Windows:** portable zip or MSIX package.
- **Linux:** `.tar.gz` tarball or `.deb` package for x64.

### Build from source

Install Rust, Node.js 24, Bun and the pinned Rune CLI:

```sh
cargo install --git https://github.com/anomalyco/rune \
  --rev 080b6271e3f0d3e15b2d7c0a718265217a6a8084 rune-cli --locked
bun install
cargo run -p framekit-desktop
```

On a machine where the pinned Rune checkout is available locally, `rune check` validates the pin.

## First-time setup

1. Launch Framekit. Onboarding shows three setup items: video engine, coding agent, and voice.
2. Open **Settings > Video engine** (or follow the prompt in a workspace) and choose **Set up video engine**. Framekit downloads and verifies Chrome headless shell and FFmpeg/FFprobe.
3. Open **Agents**. Framekit finds installed agent tools and shows a status. If an agent needs sign-in, choose **Sign in**; Framekit opens Terminal with that agent's own login command. Use **Locate...** if the executable is somewhere unusual.
4. Optionally open **Voices** and choose **Install Kokoro-82M** to enable local voiceovers. No Python is required.
5. Create a blank video or open **Templates** and use one.

## Using Framekit

### Projects and the agent

- **Projects** lists your videos. Each project is a folder containing `index.html`, `design.md`, `AGENTS.md`, media folders and a `.framekit` metadata folder. Deleting a project moves it to Framekit's trash folder.
- Open a project to see the preview stage, player, timeline and agent dock.
- In the agent dock, pick a model, describe what you want, attach references and approve permissions. For OpenCode, use the composer's **Plan** / **Build** switch; new OpenCode sessions start in Plan mode.
- When the agent edits files, Framekit checks the project for problems (`Issues` in the top bar) and renders a new draft preview.

### Templates

Open **Templates**, choose a template and fill in the form. Framekit copies the template, adds your media to `assets/template/`, fills in your values and opens the new project with the template prompt ready in the composer. Nothing is sent until you press send.

### Player and timeline

- Play/pause, step frames, jump to start/end, change speed, adjust volume, loop, switch fit mode and go fullscreen from the player.
- Shortcuts: `Space` or `K` play/pause; arrow keys step a frame (`Shift` = 1 second); `Home`/`End` jump; `M` mutes; `L` toggles loop.
- On the timeline, drag a clip to move it, drag its edges to trim it, or drag it to another track. Snapping aligns to the playhead, clip edges and timeline bounds; hold `Alt` to disable snapping.
- Use the clip inspector to mute, hide, lock or delete a clip and to reorder tracks. Undo and redo with the toolbar buttons or `Cmd/Ctrl+Z` / `Cmd/Ctrl+Shift+Z`.
- Select a clip or click the timecode to pass that selection to your next agent message. **Ask agent** fills in an editable prompt.

### Music and audio

Open **Music & audio** from the timeline toolbar or choose **+ Music**. Import MP3, M4A, AAC, WAV, FLAC or OGG files up to 50 MB, preview them and add them at the playhead. WAV works without the video engine; compressed formats need FFprobe. Select an audio clip to edit volume, mute, trim, duplicate, remove or replace its source. Imported files live in `assets/music/` and are listed in the project's audio library.

### Voiceovers

In **Voices**, choose a voice and speed, write a script and generate a WAV. Preview the result and insert it at the playhead or a start time. In a project, **Voiceover...** in the top bar opens the same composer. Voiceover files are saved under `assets/voice/`.

### Live preview

Turn on **Live** in the timeline toolbar or in Settings to render frames as you scrub or play. Live preview is muted and uses the installed video engine components. It is off by default. If it is unavailable or fails, Framekit falls back to the rendered draft preview and offers **Retry live**.

### Export

Choose **Export...**, pick a quality (Draft, Looks or Delivery) and frame rate (24, 30 or 60 fps), and start the export. Exports are saved as unique MP4 files in your export folder (Settings → Export folder, default `~/Movies/Framekit` on macOS) and never overwrite earlier files. Export history is kept in the export dialog.

### Settings, diagnostics and updates

- **Settings** covers appearance, export folder, agents, voice model, video engine, setup checklist, diagnostics and about.
- **Diagnostics** can open, copy or save a report with versions, component status, agent status and recent redacted logs.
- **Updates**: use **Check now** in Settings or Help. The optional startup check is off by default, and Framekit sends no telemetry.
- **Custom skills** are coming in a future update. The Skills item in the sidebar shows what is planned.

## Development

### Repository layout

```text
apps/desktop        Rune desktop app (framekit-desktop)
apps/web            Marketing site and documentation (React Router 8 + Cloudflare Workers)
apps/api            Release API (Hono on Cloudflare Workers)
crates/framekit-core  Shared Rust domain logic (projects, settings, timeline, skills, templates, audio, TTS, diagnostics)
services/runtime    Node 24 sidecars (media, agent, TTS) and the agent-facing framekit CLI
design/             Design tokens shared by the desktop app and website
scripts/            Token generator, asset sync, packaging, notices, QA and copy checks
packaging/          Pinned Node runtime and third-party notice manifests
docs/               Contributor and feature guides; docs/adr/ holds architecture decisions
test-fixtures/      Small media and project fixtures used by tests
```

### Development commands

Run from the repository root:

| Command                                                 | What it does                                                                     |
| ------------------------------------------------------- | -------------------------------------------------------------------------------- |
| `bun install`                                           | Install workspace dependencies                                                   |
| `bun run dev`                                           | Start the website (5173) and release API (8787) dev servers                      |
| `cargo run -p framekit-desktop`                         | Launch the desktop app                                                           |
| `bun run tokens:generate` / `bun run tokens:check`      | Regenerate or verify Rust and CSS design tokens from `design/tokens.json`        |
| `bun run versions:check`                                | Verify app version across Cargo manifests, runtime package and license manifest  |
| `bun run check` / `bun run lint` / `bun run format`     | Biome check, lint and format for JS/TS/JSON/CSS                                  |
| `bun run copy:check`                                    | Check user-facing desktop, website, README and doc copy                          |
| `bun run skills:check`                                  | Verify the bundled agent skills lock and patches                                 |
| `bun run licenses:check`                                | Verify third-party notices are current                                           |
| `bun run web:assets:check` / `bun run web:assets:sync`  | Verify or regenerate website captures, template previews, fonts and notices      |
| `bun --filter web test` / `bun --filter api test`       | Website and release API tests                                                    |
| `bun run check-types` / `bun run build`                 | Type-check and build workspace apps                                              |
| `bun run runtime:test`                                  | Run runtime sidecar and CLI tests serially                                       |
| `bun run runtime:build`                                 | Compile `services/runtime` to `dist/`                                            |
| `cargo fmt --all -- --check`                            | Check Rust formatting                                                            |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust lint                                                                        |
| `cargo test --workspace`                                | Rust domain and headless desktop tests                                           |
| `cargo test -p framekit-desktop --features spike`       | Desktop tests including capability spike tests                                   |
| `rune check` / `rune check --pins-only`                 | Verify the pinned Rune revision                                                  |
| `(cd apps/desktop && rune bundle --dry-run --json)`     | Validate bundle inputs without building                                          |
| `bun run web:qa`                                        | Headless website visual, accessibility and copy QA; writes `docs/snapshots/web/` |
| `bun run licenses:generate`                             | Regenerate `THIRD_PARTY_NOTICES.md` and bundled notices                          |

### Headless desktop snapshots

Use an isolated data folder so snapshots never touch your real library:

```sh
FRAMEKIT_HOME=/tmp/framekit-snap cargo run -p framekit-desktop -- \
  --snap target/snaps/home.png --scene home-projects --size 1440x900 --theme dark --chrome
```

See `--list-scenes` for available scenes and `apps/desktop/AGENTS.md` for contributor notes.

### Before committing

Run the relevant checks for the area you changed. For a full pass:

```sh
bun run tokens:check && bun run versions:check && bun run copy:check && bun run check
bun run skills:check && bun run licenses:check && bun run web:assets:check
bun --filter api test && bun --filter web test
bun run check-types && bun run build
bun run runtime:test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p framekit-desktop --features spike --all-targets -- -D warnings
cargo test --workspace
cargo test -p framekit-desktop --features spike -- --test-threads=1
rune check && rune check --pins-only
(cd apps/desktop && rune bundle --dry-run --json)
```

## Packaging and release

The desktop app bundles the app, its resources and a staged Node 24 runtime with production dependencies. Chrome headless shell, FFmpeg/FFprobe and the voice model are downloaded on demand and verified with SHA-256; they are not included in the installer.

### Build a bundle locally

```sh
node scripts/stage-runtime.mjs --target macos-x64 --out target/bundle-runtime/macos-x64
(cd apps/desktop && rune bundle --bin framekit-desktop \
  --out-dir ../../target/bundle --format app,dmg,app-zip \
  --icon icons/framekit.icns \
  --resource "../../target/bundle-runtime/macos-x64:resources/runtime" --json)
node scripts/verify-bundle.mjs --app target/bundle/Framekit.app --target macos-x64 --skip-headless

# Headless launch verification with a debug-profile bundle
(cd apps/desktop && rune bundle --debug --bin framekit-desktop \
  --out-dir ../../target/bundle-debug --format app \
  --icon icons/framekit.icns \
  --resource "../../target/bundle-runtime/macos-x64:resources/runtime" --json)
node scripts/verify-bundle.mjs --app target/bundle-debug/Framekit.app --target macos-x64
```

Targets are `macos-x64`, `macos-arm64`, `windows-x64`, `linux-x64` and `linux-arm64`. `scripts/verify-bundle.mjs` checks bundled resources, runtime imports and the bundled CLI; `--skip-headless` is used for release-profile bundles (which omit headless snapshots), while a debug-profile bundle runs the headless launch from a clean `FRAMEKIT_HOME`.

### CI and release workflow

- `.github/workflows/ci.yml` runs workspace checks, tests, website/API type-check and builds, deploy dry-runs, Rune checks and a desktop snapshot smoke job.
- `.github/workflows/release.yml` builds each target, stages the runtime, bundles the app, verifies the bundle, and uploads artifacts, `.sha256` sidecars and `release-manifest.json`.
- Signing is optional and uses repository secrets only: `APPLE_SIGN_IDENTITY` with notarization variables for macOS, or `WINDOWS_SIGN_PFX` / `WINDOWS_SIGN_PFX_PASS` (optional `WINDOWS_PUBLISHER`) for Windows. Without secrets the workflow produces unsigned builds.
- Nothing publishes automatically. Run **Release** with `publish: false` first, verify the artifacts with `docs/release-checklist.md`, then run it with `publish: true` to create or update the GitHub release.

See `docs/release.md` and `docs/release-checklist.md` for artifact names, packaging details and the clean-machine checklist.

## Deploying the website and release API

`apps/api` serves release data from GitHub and `apps/web` serves the website and documentation. The deployed site is `https://framekit.ankur.codes` and the deployed release API is `https://framekit-api.ankur.codes`. Each app has its own `cloudflare.config.ts`.

### Cloudflare bindings

- **API** (`apps/api`): `GITHUB_REPO` (default `Ankur02Sarkar/Frame-Kit`) and optional `GITHUB_TOKEN` secret.
- **Website** (`apps/web`): `API_ORIGIN` (default `http://127.0.0.1:8787` for local development). Set it to the deployed API origin before building production.
- Authenticate once with `cf auth login`. Credentials are required only for a real deploy.

### Verify locally

```sh
bun --filter api test
bun --filter web test
bun run web:assets:check
bun run web:qa
bun run check-types
bun run build
bun run --filter api deploy --dry-run
FRAMEKIT_API_ORIGIN="https://framekit-api.ankur.codes" bun run --filter web deploy --dry-run
```

### Deploy

```sh
# 1. Deploy the release API first
bun run --filter api deploy

# 2. Point the website at the deployed API and deploy
FRAMEKIT_API_ORIGIN="https://framekit-api.ankur.codes" bun run --filter web deploy
```

`FRAMEKIT_API_ORIGIN` sets the `API_ORIGIN` binding for the deployed website; use `https://framekit-api.ankur.codes` for production. Both Workers are already bound to their custom domains (`framekit.ankur.codes` and `framekit-api.ankur.codes`).

### Post-deploy smoke checks

1. `curl https://framekit-api.ankur.codes/api/health` returns `{"status":"ok","service":"framekit-api"}`.
2. `curl https://framekit-api.ankur.codes/api/releases/latest` returns the latest release or a JSON `no_release` error before the first release.
3. `curl -I https://framekit-api.ankur.codes/api/download/macos-arm64` returns `302` once a matching asset exists.
4. `GET /api/releases?limit=0` returns `400`, and `POST /api/releases/latest` returns `405`.
5. Open `https://framekit.ankur.codes`: `/`, `/download`, `/docs`, `/templates`, `/changelog` and `/legal/licenses` load with the production API origin (not `127.0.0.1`).
6. In the packaged desktop app, open **Settings > Updates > Check now** after a release is published; the latest version and release link should appear.

## Troubleshooting

- **Video engine needs repair**: open Settings and choose Repair. Projects and exports are untouched.
- **Agent shows Not installed**: open the diagnostics details on the agent card to see searched paths, install the agent, or use **Locate...**.
- **Sign-in does not finish**: complete login in the Terminal window, then choose Sign in again. Framekit never reads credentials from disk.
- **Preview looks stale or fails**: open **Issues**, choose Recheck or Run full check. A failed render keeps the previous preview visible.
- **Need a diagnostics report**: Settings > Diagnostics can open, copy or save a report with versions, paths and redacted logs.
- **Unsigned macOS build will not open**: approve it in System Settings > Privacy & Security, or build/sign the app yourself.

## Third-party notices and license

Framekit includes open-source software, bundled skills, fonts and components. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) or the in-app **Settings > About > View notices** dialog. The website `/legal/licenses` page mirrors the same notices.

## More documentation

- [docs/web.md](docs/web.md) - website routes, release API, asset sync and visual QA
- [docs/release.md](docs/release.md) - bundle layout, runtime staging, release workflow and update checks
- [docs/release-checklist.md](docs/release-checklist.md) - pre-release verification and publishing checklist
- [docs/templates.md](docs/templates.md) - template format and authoring
- [docs/cli.md](docs/cli.md) - agent-facing CLI reference
- [docs/audio.md](docs/audio.md), [docs/tts.md](docs/tts.md), [docs/timeline-editing.md](docs/timeline-editing.md), [docs/live-preview.md](docs/live-preview.md), [docs/skills.md](docs/skills.md)
- [docs/adr/](docs/adr/) - architecture decision records
