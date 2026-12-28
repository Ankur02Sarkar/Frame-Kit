import { BookOpen, ExternalLink, Terminal } from "lucide-react";
import { Link } from "react-router";

import { GITHUB_URL, RELEASES_URL } from "~/lib/site";

const sections = [
  { id: "overview", label: "How Framekit works" },
  { id: "requirements", label: "Requirements" },
  { id: "install", label: "Install and first launch" },
  { id: "harness", label: "Connect your coding agent" },
  { id: "video-engine", label: "Video engine" },
  { id: "agent-video", label: "Make a video with your agent" },
  { id: "templates", label: "Templates" },
  { id: "timeline", label: "Timeline and editing" },
  { id: "audio", label: "Music and audio" },
  { id: "tts", label: "Voiceovers" },
  { id: "live-preview", label: "Live preview" },
  { id: "export", label: "Export" },
  { id: "settings", label: "Settings, updates and diagnostics" },
  { id: "troubleshooting", label: "Troubleshooting" },
  { id: "privacy", label: "Privacy and local-first" },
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
          <h1 className="page-title max-w-3xl">Framekit guide.</h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Install Framekit, connect your coding agent, install the video
            engine, and make your first video. This guide covers projects,
            templates, the timeline, music, voiceovers, live preview and export.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">
              <Terminal className="size-3" aria-hidden="true" /> Desktop guide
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
            Need an installer? See the{" "}
            <Link
              to="/download"
              className="text-ember underline underline-offset-4"
            >
              Download page
            </Link>
            . No public release yet? Follow the build steps below.
          </div>
        </aside>

        <article className="prose-doc min-w-0">
          <h2 id="overview">How Framekit works</h2>
          <p>
            Framekit is a desktop app for making videos with a coding agent you
            already use. It connects to agents that support the{" "}
            <strong>Agent Client Protocol (ACP)</strong> and gives the agent a
            private project to work in.
          </p>
          <ul>
            <li>
              <strong>Projects stay private.</strong> Each project contains an{" "}
              <code>index.html</code> composition, a <code>design.md</code>{" "}
              brief, an <code>AGENTS.md</code> file for the agent, and project
              metadata. Framekit keeps projects in a private app library.
            </li>
            <li>
              <strong>Your agent edits the files.</strong> Framekit watches the
              project, checks it for problems, renders a draft preview in the
              background, and updates the player when it is ready.
            </li>
            <li>
              <strong>You direct and polish.</strong> Use the agent dock to ask
              for changes, approve tool permissions and attach references. Use
              the player, timeline, templates, music tools and voice studio for
              the rest.
            </li>
            <li>
              <strong>Export stays local.</strong> Exports are saved as unique
              MP4 files in your export folder, separate from project files.
            </li>
          </ul>
          <div className="callout">
            <strong className="text-ink">
              Coding agents are bring-your-own.
            </strong>{" "}
            Framekit does not bundle OpenCode, Claude Code, Antigravity or Codex
            and never asks for API keys. Install the agent tool yourself;
            Framekit finds it and opens Terminal for its own sign-in.
          </div>

          <h2 id="requirements">Requirements</h2>
          <ul>
            <li>
              <strong>Desktop OS:</strong> macOS 13 Ventura or later (Apple
              Silicon or Intel), Windows 10/11 x64, or a modern Linux desktop
              (x64 or arm64).
            </li>
            <li>
              <strong>A coding agent</strong> installed and signed in: OpenCode,
              Claude Code, Google Antigravity, or Codex. Framekit shows a hint
              when your installed version is older than the tested version.
            </li>
            <li>
              <strong>Disk space</strong> for the app, the video engine
              components (Chrome headless shell and FFmpeg/FFprobe) and the
              optional voice model.
            </li>
            <li>
              <strong>No system FFmpeg needed:</strong> Framekit downloads and
              verifies its own video engine components.
            </li>
          </ul>

          <h2 id="install">Install and first launch</h2>
          <ol>
            <li>
              Download the build for your platform from the{" "}
              <Link to="/download">download page</Link>. macOS builds use a disk
              image or zip; Windows uses a portable zip or MSIX; Linux uses a
              tarball or <code>.deb</code>.
            </li>
            <li>
              Open Framekit. On first launch, onboarding walks through setup:
              the video engine, your coding agent, and the optional voice model.
            </li>
            <li>
              Framekit keeps projects in a private app library. Choose an export
              folder in Settings or from the Export dialog.
            </li>
            <li>
              Create a blank video or start from a template. Framekit saves your
              settings and reopens your last project on the next launch.
            </li>
          </ol>

          <h2 id="harness">Connect your coding agent</h2>
          <p>
            Open <strong>Agents</strong> from the left sidebar. Framekit checks
            common install locations and your PATH for each agent, reads its
            version, and shows a status: <em>Ready</em>, <em>Sign-in needed</em>
            , <em>Outdated</em>, <em>Not installed</em>, or <em>Error</em>.
          </p>
          <ul>
            <li>
              <strong>OpenCode:</strong> uses its built-in ACP mode (
              <code>opencode acp</code>). Sign in with{" "}
              <code>opencode auth login</code> from the Agents screen.
            </li>
            <li>
              <strong>Claude Code:</strong> uses the Claude Code ACP adapter and
              your installed <code>claude</code> executable. Sign in with{" "}
              <code>claude auth login</code> or the adapter’s Terminal sign-in.
            </li>
            <li>
              <strong>Google Antigravity:</strong> uses its ACP mode (
              <code>agy acp</code>).
            </li>
            <li>
              <strong>Codex:</strong> uses the Codex ACP adapter and your
              installed <code>codex</code>. Run <code>codex login</code> in your
              own terminal.
            </li>
          </ul>
          <p>
            If your agent is installed somewhere unusual, choose{" "}
            <strong>Locate…</strong> on its card to pick the executable. The
            model list comes from the agent session itself. In the workspace
            dock you can search models and, for OpenCode, switch between{" "}
            <strong>Plan</strong> and <strong>Build</strong> mode from the
            composer. New OpenCode sessions start in Plan mode.
          </p>
          <p>
            Sign-in runs the agent’s own command in Terminal. Framekit never
            reads, copies or stores your agent credentials.
          </p>

          <h2 id="video-engine">Video engine</h2>
          <p>
            Framekit installs the components used to render previews, probe
            media and export video under its app-data folder:
          </p>
          <ul>
            <li>
              <strong>Chrome headless shell</strong> for rendering frames.
            </li>
            <li>
              <strong>FFmpeg and FFprobe</strong> for encoding and media
              inspection.
            </li>
          </ul>
          <p>
            Open <strong>Settings → Video engine</strong> and choose{" "}
            <strong>Set up video engine</strong>, or follow the prompt in a
            workspace when you first preview. Downloads are checked against
            pinned SHA-256 hashes and can be verified, repaired, or removed
            later. If a file is damaged, Settings shows{" "}
            <strong>Repair needed</strong> and a repair downloads a fresh copy
            without touching your projects.
          </p>
          <p>
            Previews and exports do not check for updates or send telemetry.
          </p>

          <h2 id="agent-video">Make a video with your agent</h2>
          <ol>
            <li>
              Open a project and use the agent dock on the right. Pick a model,
              choose a mode when the agent offers one, and describe the video
              you want.
            </li>
            <li>
              Attach images, video, audio, documents or links with the
              attachment buttons or the Add link field. Files are copied into
              the project’s <code>references/</code> folder.
            </li>
            <li>
              Review plans, tool calls and permission requests as the agent
              works. Choose <strong>Allow once</strong>,{" "}
              <strong>Always allow</strong>, <strong>Deny</strong> or dismiss a
              request.
            </li>
            <li>
              When the agent edits the project, Framekit checks it for problems
              and renders a new draft preview. A stale preview stays playable
              while the new one renders.
            </li>
            <li>
              Open <strong>Issues</strong> in the top bar to see problems found
              by the project check. Use <strong>Recheck</strong> or{" "}
              <strong>Run full check</strong> at any time.
            </li>
          </ol>
          <p>
            You can stop a running turn, start a new session, or restart the
            agent if it stops responding. Your conversation is saved with the
            project so you can pick it up again later.
          </p>

          <h2 id="templates">Templates</h2>
          <p>
            Open <strong>Templates</strong> to browse the four bundled projects:
            Launch Promo, Social Reel, Kinetic Title and List Explainer. Each
            card plays a preview rendered from the template and shows its aspect
            ratio, frame rate, length and tags.
          </p>
          <ol>
            <li>
              Pick a template and choose <strong>Use template</strong>.
            </li>
            <li>
              Fill in the form: text, long text, color, number, on/off choices,
              options, links and media fields with validation, defaults and file
              pickers.
            </li>
            <li>
              Framekit copies the project, adds your media to{" "}
              <code>assets/template/</code>, fills your values into the project
              files and opens the workspace with the template prompt ready in
              the composer. Nothing is sent until you press send.
            </li>
            <li>
              The agent receives your template values in its context so later
              edits keep them.
            </li>
          </ol>

          <h2 id="timeline">Timeline and editing</h2>
          <p>
            The player and timeline sit below the preview. Use the player
            controls to play, pause, step a frame, change speed, adjust volume,
            loop, fit the frame or go fullscreen. On the timeline you can:
          </p>
          <ul>
            <li>
              Scrub the playhead, zoom, fit the project, and follow the playhead
              during playback.
            </li>
            <li>
              Select a clip to see its details and edit it: drag the clip to
              move it, drag either edge to trim it, or drag it to another track.
              Snapping aligns to the playhead, clip edges and timeline bounds;
              hold Alt to turn snapping off.
            </li>
            <li>
              Mute, hide or lock a clip, delete a clip with confirmation, and
              change track order.
            </li>
            <li>
              Undo and redo edits from the timeline toolbar or with{" "}
              <code>Cmd/Ctrl+Z</code> and <code>Cmd/Ctrl+Shift+Z</code>. If
              another program changes the files, Framekit asks you to reload
              before applying the next edit.
            </li>
            <li>
              Select a clip or click the timecode to attach that selection to
              your next message. <strong>Ask agent</strong> fills in an editable
              prompt with the clip and playhead context; it never sends
              automatically.
            </li>
          </ul>

          <h2 id="audio">Music and audio</h2>
          <p>
            Open <strong>Music &amp; audio</strong> from the timeline toolbar or
            choose <strong>+ Music</strong>. You can import MP3, M4A, AAC, WAV,
            FLAC or OGG files up to 50 MB, preview them, and add them at the
            playhead. Two original loops are included with the app.
          </p>
          <ul>
            <li>
              WAV files work without the video engine. Compressed formats need
              FFprobe from the video engine.
            </li>
            <li>
              Select an audio clip on the timeline to open the inspector:
              volume, mute, trim in/out, duplicate, remove, and replace the
              source for music clips.
            </li>
            <li>
              Imported music is copied into <code>assets/music/</code> and
              listed in the project’s audio library. Removing a library item
              only deletes the file when no clip uses it.
            </li>
          </ul>

          <h2 id="tts">Voiceovers</h2>
          <p>
            Open <strong>Voices</strong> and choose{" "}
            <strong>Install Kokoro-82M</strong> to download the voice model and
            28 English voices. No Python is required.
          </p>
          <ul>
            <li>
              Search voices, preview each voice with the audio player, pick a
              default voice and choose a speed from 0.5× to 2×.
            </li>
            <li>
              Write a script in the composer. Framekit shows the character count
              and estimated length, splits long scripts into chunks, and
              generates a 24 kHz mono WAV file.
            </li>
            <li>
              Preview the result, then insert it as a voiceover clip at the
              playhead or a start time you choose in the current project.
            </li>
            <li>
              In a project, <strong>Voiceover…</strong> in the top bar opens the
              same composer for the current project.
            </li>
          </ul>

          <h2 id="live-preview">Live preview</h2>
          <p>
            Turn on <strong>Live</strong> in the timeline toolbar or in
            Settings. Framekit renders frames in headless Chrome as you scrub or
            play, so you can check motion without waiting for a full draft
            render.
          </p>
          <ul>
            <li>
              Live preview is muted and skips some capture steps. Use the
              rendered draft preview for audio and for the final look.
            </li>
            <li>
              If live preview is unavailable, slow, or the engine is not
              installed, Framekit shows a message and returns to the rendered
              draft preview. Choose <strong>Retry live</strong> to try again.
            </li>
            <li>
              Live preview is off by default and uses the video engine
              components you installed.
            </li>
          </ul>

          <h2 id="export">Export</h2>
          <p>
            Choose <strong>Export…</strong> in the workspace top bar. Pick a
            quality (Draft, Looks or Delivery) and frame rate (24, 30 or 60
            fps), watch progress, and cancel if needed.
          </p>
          <ul>
            <li>
              Exports are saved as unique MP4 files in your export folder,
              separate from project files, and never overwrite earlier files.
              Export history is shown in the export dialog.
            </li>
            <li>
              If an export is running, it takes priority over a background
              preview render. Cancelling an export keeps earlier exports and
              history intact.
            </li>
            <li>
              Player shortcuts: <code>Space</code> or <code>K</code> play/pause,{" "}
              <code>←</code>/<code>→</code> step a frame (with{" "}
              <code>Shift</code> = 1 second), <code>Home</code>/<code>End</code>{" "}
              jump to start/end, <code>M</code> mute and <code>L</code> loop.
            </li>
          </ul>

          <h2 id="settings">Settings, updates and diagnostics</h2>
          <ul>
            <li>
              <strong>Appearance:</strong> System, Light or Dark theme.
            </li>
            <li>
              <strong>Export folder:</strong> choose where finished videos are
              saved. Default is <code>~/Movies/Framekit</code> on macOS and{" "}
              <code>~/Videos/Framekit</code> elsewhere.
            </li>
            <li>
              <strong>Agents, Voice and Video engine:</strong> manage your agent
              connections, voice model and engine components.
            </li>
            <li>
              <strong>Diagnostics:</strong> open, copy or save a report with app
              versions, paths, component status, agent status and recent
              redacted logs.
            </li>
            <li>
              <strong>Updates:</strong> choose <strong>Check now</strong> in
              Settings or Help. An optional startup check is off by default.
              Framekit never sends telemetry.
            </li>
            <li>
              <strong>Custom skills</strong> are coming in a future update. The
              Skills item in the sidebar shows what is planned.
            </li>
          </ul>

          <h2 id="troubleshooting">Troubleshooting</h2>
          <ul>
            <li>
              <strong>“Video engine needs repair”</strong>: open Settings and
              choose Repair. A checksum failed for an installed component;
              repair downloads a fresh copy. Projects are untouched.
            </li>
            <li>
              <strong>Your agent shows “Not installed”</strong>: open the
              diagnostics details on the agent’s card to see where Framekit
              looked, install the agent, or use <strong>Locate…</strong> to pick
              its executable.
            </li>
            <li>
              <strong>Sign-in does not finish</strong>: complete login in the
              Terminal window. If it times out, choose Sign in again. Framekit
              never reads credentials from disk.
            </li>
            <li>
              <strong>A preview fails or looks old</strong>: open{" "}
              <strong>Issues</strong>, choose Recheck or Run full check. A
              failed render keeps the previous preview visible.
            </li>
            <li>
              <strong>Report a bug</strong>: open Settings → Diagnostics to copy
              or save the report, or use the GitHub issues link in the footer.
            </li>
          </ul>
          <p>
            More developer documentation lives in the{" "}
            <a
              href={`${GITHUB_URL}#readme`}
              target="_blank"
              rel="noreferrer noopener"
            >
              repository README
            </a>
            .
          </p>

          <h2 id="privacy">Privacy and local-first</h2>
          <ul>
            <li>
              No Framekit account, no cloud sync and no analytics or telemetry.
            </li>
            <li>
              Projects, previews, voice files, chat transcripts and settings
              live in Framekit’s private app-data library on this device.
              Finished videos live in your export folder.
            </li>
            <li>
              Network access happens only for your actions: component and model
              downloads, your agent talking to its model provider, links you
              attach as references, and the optional update check.
            </li>
            <li>
              Logs rotate at 1 MiB and hide emails and token-like values.
              Diagnostics shows the same redacted report before you copy or save
              it.
            </li>
            <li>
              Deleting a project moves its folder to Framekit’s own trash folder
              instead of deleting it immediately.
            </li>
          </ul>

          <h2 id="build-from-source">Build from source</h2>
          <p>
            To run Framekit from source, install Rust, Node 24, Bun and the
            pinned Rune CLI.
          </p>
          <CodeBlock>{`# Install the pinned Rune CLI (once)
cargo install --git https://github.com/anomalyco/rune \\
  --rev 080b6271e3f0d3e15b2d7c0a718265217a6a8084 rune-cli --locked

# Install workspace dependencies
bun install

# Run the desktop app
cargo run -p framekit-desktop`}</CodeBlock>
          <p>
            See the repository{" "}
            <a
              href={`${GITHUB_URL}#readme`}
              target="_blank"
              rel="noreferrer noopener"
            >
              README
            </a>{" "}
            for development commands, tests, packaging and release steps.
          </p>
          <p>
            No public release yet? Watch{" "}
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
