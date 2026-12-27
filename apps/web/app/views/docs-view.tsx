import { BookOpen, ExternalLink, Terminal } from "lucide-react";
import { Link } from "react-router";

import { GITHUB_URL, RELEASES_URL } from "~/lib/site";

const sections = [
  { id: "overview", label: "How Framekit works" },
  { id: "requirements", label: "Requirements" },
  { id: "install", label: "Install & first launch" },
  { id: "harness", label: "Connect a harness" },
  { id: "video-engine", label: "Video engine" },
  { id: "templates", label: "Templates" },
  { id: "skills", label: "Skills & CLI" },
  { id: "tts", label: "Kokoro voiceovers" },
  { id: "audio", label: "Music & timeline" },
  { id: "live-preview", label: "Live preview" },
  { id: "export", label: "Preview, issues & export" },
  { id: "troubleshooting", label: "Troubleshooting" },
  { id: "privacy", label: "Privacy & local-first" },
  { id: "build-from-source", label: "Build from source" },
];

function CodeBlock({ children }: { children: string }) {
  return (
    <pre>
      <code>{children}</code>
    </pre>
  );
}

export function DocsView() {
  return (
    <>
      <section className="hero-surface border-b border-line">
        <div className="site-container py-16 sm:py-20">
          <div className="eyebrow mb-4">
            <BookOpen className="size-3.5" aria-hidden="true" />
            Documentation
          </div>
          <h1 className="page-title max-w-3xl">
            Everything you need to make your first video.
          </h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Framekit is a desktop studio for agent-made video. This guide covers
            connecting a coding agent harness, setting up the video engine and
            voice model, using templates and skills, editing the timeline, and
            exporting — all without a Framekit account.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">
              <Terminal className="size-3" aria-hidden="true" /> Desktop
              quickstart
            </span>
            <span className="chip">macOS · Windows · Linux</span>
            <a
              href={GITHUB_URL}
              target="_blank"
              rel="noreferrer noopener"
              className="chip"
            >
              GitHub source
              <ExternalLink className="size-3" aria-hidden="true" />
            </a>
          </div>
        </div>
      </section>

      <div className="site-container grid gap-10 py-12 sm:py-16 lg:grid-cols-[220px_minmax(0,1fr)] lg:gap-14">
        <aside className="lg:sticky lg:top-24 lg:self-start">
          <nav aria-label="On this page" className="panel p-4">
            <div className="footer-heading mb-2 px-2">On this page</div>
            <ul className="grid gap-0.5">
              {sections.map((section) => (
                <li key={section.id}>
                  <a
                    href={`#${section.id}`}
                    className="block rounded-md px-2 py-1.5 text-[13px] leading-snug text-ink-muted no-underline transition-colors hover:bg-surface-raised hover:text-ink"
                  >
                    {section.label}
                  </a>
                </li>
              ))}
            </ul>
          </nav>
          <div className="mt-4 hidden rounded-xl border border-line bg-surface-raised p-4 text-xs leading-relaxed text-ink-faint lg:block">
            Need a release installer? See{" "}
            <Link
              to="/download"
              className="text-ember underline underline-offset-4"
            >
              Download
            </Link>
            . No public release yet? Build locally below.
          </div>
        </aside>

        <article className="prose-doc min-w-0">
          <h2 id="overview">How Framekit works</h2>
          <p>
            Framekit is a native Rust desktop app built on <strong>Rune</strong>
            . It does not ship its own video editor rendering engine or AI
            model. Instead it connects to the coding-agent harness you already
            use over the <strong>Agent Client Protocol (ACP)</strong>, then
            gives that agent a real project folder and a set of tools:
          </p>
          <ul>
            <li>
              <strong>Projects are folders.</strong> Each project is a
              HyperFrames composition (<code>index.html</code> with HTML/CSS and
              a deterministic GSAP timeline), a<code>design.md</code>, an{" "}
              <code>AGENTS.md</code> brief, and <code>.framekit/</code>
              metadata.
            </li>
            <li>
              <strong>The agent edits files.</strong> Framekit watches the
              project, lints it, and renders a draft preview in the background.
              You can also use live scrub preview in headless Chrome.
            </li>
            <li>
              <strong>You direct and polish.</strong> Use the agent dock to
              prompt, review plans, approve tool permissions and attach
              references. Use the native player, timeline, audio inspector,
              templates and voice studio for the rest.
            </li>
            <li>
              <strong>Export is local.</strong> Exports are unique MP4 files
              under <code>renders/</code> with history and checksums.
            </li>
          </ul>
          <div className="callout">
            <strong className="text-ink">
              Agent harnesses are bring-your-own.
            </strong>{" "}
            Framekit never bundles OpenCode, Claude Code, Antigravity or Codex
            and never asks for API keys. Install a harness yourself; Framekit
            detects it and opens Terminal for its own sign-in flow.
          </div>

          <h2 id="requirements">Requirements</h2>
          <ul>
            <li>
              <strong>Desktop OS:</strong> macOS 13 Ventura or later (Apple
              Silicon or Intel), Windows 10/11 x64, or a modern Linux desktop
              (x64/arm64).
            </li>
            <li>
              <strong>An agent harness CLI</strong> installed and signed in:
              OpenCode, Claude Code, Google Antigravity, or Codex. Framekit
              validates tested minimum versions and shows an update hint when
              your CLI is older.
            </li>
            <li>
              <strong>Disk space:</strong> the installer plus on-demand video
              engine components (Chrome headless shell and FFmpeg/FFprobe) and
              the optional Kokoro voice model.
            </li>
            <li>
              <strong>Optional:</strong> FFmpeg/FFprobe on your PATH is not
              required — Framekit downloads and verifies its own pinned builds.
            </li>
          </ul>

          <h2 id="install">Install &amp; first launch</h2>
          <ol>
            <li>
              Download the build for your platform from{" "}
              <Link to="/download">the download page</Link>. macOS builds use a
              disk image or zip; Windows uses a portable zip/MSIX; Linux uses a
              tarball or <code>.deb</code>.
            </li>
            <li>
              Open Framekit. On first launch the onboarding walks through three
              setup items: video engine, agent harness, and voice.
            </li>
            <li>
              Choose where projects live. The default is inside Framekit’s
              app-data folder; you can point the Projects folder setting
              anywhere writable.
            </li>
            <li>
              Create a blank video or start from a template. Settings are saved
              atomically in <code>&lt;dataDir&gt;/settings.json</code>; a
              corrupt settings file is quarantined and defaults are loaded with
              a warning.
            </li>
          </ol>

          <h2 id="harness">Connect your agent harness</h2>
          <p>
            Open <strong>Agents</strong> from the left rail. Framekit scans
            common install locations and PATH for each harness, resolves
            symlinks, checks <code>--version</code>, and shows a status pill:{" "}
            <em>Ready</em>, <em>Sign-in needed</em>, <em>Outdated</em>,{" "}
            <em>Not installed</em>, or <em>Error</em>.
          </p>
          <ul>
            <li>
              <strong>OpenCode:</strong> native ACP command{" "}
              <code>opencode acp</code>. Sign in with{" "}
              <code>opencode auth login</code> from the Agents screen; Framekit
              opens Terminal and polls auth status.
            </li>
            <li>
              <strong>Claude Code:</strong> uses the bundled Apache-2.0 ACP
              adapter and your installed <code>claude</code> executable. Sign in
              with <code>claude auth login</code> or the adapter’s terminal
              method.
            </li>
            <li>
              <strong>Google Antigravity:</strong> native ACP via{" "}
              <code>agy acp</code>.
            </li>
            <li>
              <strong>Codex:</strong> uses the bundled ACP adapter and your
              installed <code>codex</code>; run <code>codex login</code> in your
              own terminal.
            </li>
          </ul>
          <p>
            If a harness lives somewhere unusual, use <strong>Locate…</strong>{" "}
            on its card to pick the executable. The chosen path is saved in
            settings and passed to the agent host. Model lists come from the
            live ACP session’s config options and are cached for six hours with
            backoff on failures; the dock’s model picker is searchable and
            includes dependent options such as mode, thinking level or speed
            when the harness exposes them.
          </p>
          <p>
            Credentials never enter Framekit’s storage. Sign-in uses argv-only
            launcher scripts in the app-runtime folder that are deleted
            afterward, and stderr/permission text is redacted for emails and
            token-like strings.
          </p>

          <h2 id="video-engine">Video engine setup</h2>
          <p>
            Rendering and media probing use managed components installed under{" "}
            <code>&lt;dataDir&gt;/runtime/components/</code>:
          </p>
          <ul>
            <li>
              <strong>Chrome headless shell</strong> pinned to{" "}
              <code>158.0.8127.107</code> (matches HyperFrames{" "}
              <code>0.10.63</code>).
            </li>
            <li>
              <strong>FFmpeg + FFprobe</strong> pinned to <code>6.1.1</code>.
            </li>
          </ul>
          <p>
            Go to <strong>Settings → Video engine</strong> and choose{" "}
            <strong>Set up video engine</strong> (or follow the prompt in a
            workspace when you first preview). Each download is verified against
            a pinned SHA-256, extracted safely, written with a receipt, and can
            be verified, repaired, or removed later. If a file becomes damaged,
            Settings shows a <strong>Repair needed</strong> alert and the Home
            setup strip marks the item — repairing downloads a fresh verified
            copy without touching your projects.
          </p>
          <p>
            All HyperFrames commands run offline: update checks, telemetry,
            auto-install, preview discovery and skill sync are disabled, and an
            isolated config directory keeps <code>~/.hyperframes</code> state
            out of renders.
          </p>

          <h2 id="templates">Templates</h2>
          <p>
            Open <strong>Templates</strong> to browse four bundled HyperFrames
            projects: Launch Promo, Social Reel, Kinetic Title and List
            Explainer. Each card plays a real preview loop rendered from the
            bundled composition and lists its aspect, frame rate, duration and
            tags.
          </p>
          <ol>
            <li>
              Pick a template and choose <strong>Use template</strong>.
            </li>
            <li>
              Fill in the typed form — text, long text, color, number, boolean,
              enum, URL and media variables with validation, defaults and file
              pickers.
            </li>
            <li>
              Framekit clones the project folder, copies chosen media into{" "}
              <code>assets/template/</code>, bakes values into the composition’s
              variable declaration and fallbacks, writes{" "}
              <code>.framekit/template.json</code>, and opens the workspace with
              the template prompt prefilled in the composer (not sent until you
              press send).
            </li>
            <li>
              The agent receives the template values in its context so later
              edits preserve them.
            </li>
          </ol>

          <h2 id="skills">Skills &amp; the offline framekit CLI</h2>
          <p>
            Framekit ships a locked skill catalogue: Framekit Core plus the
            official HyperFrames <code>0.10.63</code> core skills (hyperframes,
            hyperframes-cli, hyperframes-registry and media-use). The catalogue
            is injected into every agent session with a mandatory policy saying
            to use HyperFrames for video work, stay offline, read the project
            files first and keep edits inside the project.
          </p>
          <p>
            Agent sessions get a PATH shim so harnesses can run{" "}
            <code>framekit</code> commands offline:
          </p>
          <CodeBlock>{`framekit skill list [--json]
framekit skill get <uid|name>
framekit skill path <uid>
framekit hf lint
framekit look --at 0,2.5 --out preview/looks
framekit render --quality draft --fps 30
framekit project info [--json]
framekit template info [--json]
framekit tts --voice af_heart --text "Hello"
framekit audio add --file assets/music/loop.wav --start 0`}</CodeBlock>
          <p>
            Network-oriented <code>framekit hf</code> subcommands (cloud,
            publish, upgrade, usage beacons and similar) are blocked with an
            offline error. The Skills screen shows the locked bundled skills,
            lets you enable/disable or remove installed extras, and installs a
            skill from a local folder with validation. System guidance is sent
            natively when the harness advertises ACP system prompt support, with
            a first-message fallback otherwise; context is re-sent only when it
            changes or after context compaction.
          </p>

          <h2 id="tts">Local Kokoro voiceovers</h2>
          <p>
            Open <strong>Voices</strong>. Choose{" "}
            <strong>Install Kokoro-82M</strong> to download the quantized ONNX
            model and 28 English voice packs from a pinned Hugging Face revision
            into Framekit’s component folder (checksum-verified, resumable,
            cancellable). No Python is required: synthesis runs through Node
            with onnxruntime.
          </p>
          <ul>
            <li>
              Search voices, preview them with the native audio player, pick a
              default voice and a speed preset (0.5×–2×).
            </li>
            <li>
              Write a script in the composer; Framekit chunks long text and
              shows estimated duration.
            </li>
            <li>
              Generate a 24 kHz mono PCM16 WAV, preview it, then insert it as a
              voiceover clip at the playhead or start time of the current
              project.
            </li>
            <li>
              Agents can call <code>framekit tts</code> directly; the bundled
              media-use skill points to Framekit’s local TTS instead of Python
              installs.
            </li>
          </ul>

          <h2 id="audio">Music, audio and timeline editing</h2>
          <p>
            The timeline dock shows a frame strip, track lanes, clip bars,
            waveform bars and a draggable playhead. Use the zoom controls and
            Fit to frame the project, and follow the playhead while playing.
          </p>
          <ul>
            <li>
              <strong>Music &amp; audio</strong> (timeline toolbar → Add music)
              imports MP3, M4A, AAC, WAV, FLAC or OGG files (max 50 MB) into{" "}
              <code>assets/music/</code>, keeps metadata in{" "}
              <code>.framekit/audio.json</code>, and includes two original CC0
              loops. WAV imports work without the video engine; compressed
              formats need FFprobe.
            </li>
            <li>
              Selecting an audio clip opens the inspector: volume, mute, trim
              in/out, duplicate, remove and (for music) replace source. Edits
              patch only the root <code>&lt;audio&gt;</code> element in{" "}
              <code>index.html</code> and fail with a conflict notice if the
              file changed since it was read.
            </li>
            <li>
              Direct timeline edits support drag move, trim handles, vertical
              lane changes, snapping (playhead, clip edges, start/end; hold Alt
              to bypass), mute/hide/lock flags, delete with confirmation, and
              track order. Edits apply only to parser-resolved clips with a DOM
              locator and revalidate before writing.
            </li>
            <li>
              <strong>Undo/redo</strong> stores 50 snapshot entries under{" "}
              <code>.framekit/history/</code> and refuses to apply when another
              writer changed the files (reloading the timeline first).
            </li>
            <li>
              Selecting a clip or clicking the timecode adds a structured
              selection chip to the composer; <strong>Ask agent</strong>{" "}
              prefills an editable prompt with the clip and playhead context —
              it never auto-sends.
            </li>
          </ul>

          <h2 id="live-preview">Live preview</h2>
          <p>
            Enable <strong>Live</strong> in the workspace timeline toolbar or
            Settings. Framekit serves the project on a loopback server with a
            random token, launches the managed headless Chrome with
            deterministic network-blocked flags, injects the HyperFrames
            runtime, and captures JPEG frames over the Chrome DevTools Protocol
            as you scrub or play.
          </p>
          <ul>
            <li>
              Seeks are coalesced (one in flight, latest queued) and playback is
              muted; the rendered draft remains the audio and export path.
            </li>
            <li>
              Requests are measured against a benchmark gate (median seek &lt;
              150 ms, p95 &lt; 350 ms, fidelity checks) recorded in the
              repository.
            </li>
            <li>
              If Chrome, the session, or the engine is unavailable or slow,
              Framekit shows a fallback banner and returns to the rendered draft
              preview; Retry reopens live mode.
            </li>
          </ul>

          <h2 id="export">Preview, issues &amp; export</h2>
          <p>
            When the video engine is ready and auto-preview is on, opening a
            project or changing files renders a draft preview (debounced 800 ms)
            with one global render queue: previews can coalesce and cancel stale
            renders, exports preempt previews, and only successful renders swap
            into the player. A stale preview stays playable until the new one is
            ready.
          </p>
          <ul>
            <li>
              <strong>Project issues</strong> in the top bar runs HyperFrames
              lint after changes and offers Recheck lint plus a manual Run full
              check.
            </li>
            <li>
              <strong>Export…</strong> writes a unique file under{" "}
              <code>renders/</code> with quality, frame rate, progress and
              cancel. Export history is stored in{" "}
              <code>.framekit/renders.json</code>; exports never overwrite
              existing files.
            </li>
            <li>
              The native player supports play/pause, frame stepping, seeking,
              speed 0.5×–2×, volume, mute, loop, Fit/Fill/Stretch and
              fullscreen, with keyboard shortcuts (Space, arrows with Shift for
              1 s, Home/End, M, L).
            </li>
          </ul>

          <h2 id="troubleshooting">Troubleshooting &amp; diagnostics</h2>
          <ul>
            <li>
              <strong>“Video engine needs repair”</strong> — open Settings and
              choose Repair video engine. Checksums failed for an installed
              Chrome or FFmpeg file; repair downloads a fresh copy. Projects are
              untouched.
            </li>
            <li>
              <strong>Harness stays “Not installed”</strong> — check the Agents
              diagnostics expander for searched paths, install the harness, or
              use Locate… to point at its executable.
            </li>
            <li>
              <strong>Sign-in doesn’t finish</strong> — complete login in the
              Terminal window; if it times out, press Sign in again. Framekit
              never reads credentials from disk.
            </li>
            <li>
              <strong>Preview fails or looks stale</strong> — open Project
              issues, run Recheck lint, or run the full check. Render errors
              keep the previous preview visible.
            </li>
            <li>
              <strong>Report a bug:</strong> Settings → Diagnostics has Open
              report, Copy diagnostics and Save… The report includes Framekit
              version, OS/arch, Rune rev, runtime/Node version, data paths,
              project count, component statuses with paths/sizes, harness rows
              and the last 40 lines of each redacted log.
            </li>
            <li>
              <strong>Check for updates</strong> — Settings → Updates (manual
              Check now; optional opt-in startup check, off by default). No
              telemetry is sent.
            </li>
          </ul>
          <p>
            More detail is in the repository docs:{" "}
            <a
              href={`${GITHUB_URL}/blob/main/docs/release.md`}
              target="_blank"
              rel="noreferrer noopener"
            >
              packaging/release
            </a>
            ,{" "}
            <a
              href={`${GITHUB_URL}/blob/main/docs/cli.md`}
              target="_blank"
              rel="noreferrer noopener"
            >
              CLI reference
            </a>{" "}
            and{" "}
            <a
              href={`${GITHUB_URL}/tree/main/docs/adr`}
              target="_blank"
              rel="noreferrer noopener"
            >
              architecture decisions
            </a>
            .
          </p>

          <h2 id="privacy">Privacy &amp; local-first</h2>
          <ul>
            <li>
              No Framekit account, no cloud sync and no analytics/telemetry.
            </li>
            <li>
              Projects, renders, previews, voice audio, chat transcripts and
              skill state live under your projects folder and app-data folder on
              this device.
            </li>
            <li>
              Network access happens only for your actions: component/model
              downloads, your harness talking to its model provider, links you
              attach as references, and an opt-in update check.
            </li>
            <li>
              Logs rotate at 1 MiB and redact emails and token-like values.
              Diagnostics shows the same redacted report before copying or
              saving.
            </li>
            <li>
              Deleting a project moves its folder to Framekit’s app-managed
              trash rather than destroying it immediately.
            </li>
          </ul>

          <h2 id="build-from-source">Build from source</h2>
          <p>
            Until a release is published (or if you want to hack on Framekit),
            build the desktop app locally. Requirements: Rust, the pinned Rune
            CLI, Node 24 and Bun.
          </p>
          <CodeBlock>{`# Install the pinned Rune CLI (once)
cargo install --git https://github.com/anomalyco/rune \\
  --rev 080b6271e3f0d3e15b2d7c0a718265217a6a8084 rune-cli --locked

# Install workspace dependencies
bun install

# Build/run the desktop app
cargo run -p framekit-desktop

# Or build a packaged app (macOS example)
node scripts/stage-runtime.mjs --target macos-x64 --out target/bundle-runtime/macos-x64
(cd apps/desktop && rune bundle --bin framekit-desktop \\
  --out-dir ../../target/bundle --format app,dmg,app-zip \\
  --icon icons/framekit.icns \\
  --resource "../../target/bundle-runtime/macos-x64:resources/runtime" --json)
node scripts/verify-bundle.mjs --app target/bundle/Framekit.app --target macos-x64`}</CodeBlock>
          <p>
            Use <code>FRAMEKIT_HOME=&lt;temp dir&gt;</code> when running
            snapshots or tests so your real project library is untouched. See
            the repository{" "}
            <a href={GITHUB_URL} target="_blank" rel="noreferrer noopener">
              README and AGENTS guides
            </a>{" "}
            for the full verification sweep, runtime tests and release
            checklist.
          </p>
          <p>
            There is no public release yet? Watch{" "}
            <a href={RELEASES_URL} target="_blank" rel="noreferrer noopener">
              GitHub releases
            </a>{" "}
            or build from source above.
          </p>
        </article>
      </div>
    </>
  );
}
