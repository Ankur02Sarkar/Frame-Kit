import {
  ArrowRight,
  AudioLines,
  Check,
  Clapperboard,
  Download,
  Film,
  Layers,
  Mic,
  MonitorPlay,
  Puzzle,
  ShieldCheck,
  Sparkles,
  Terminal,
  Timer,
  Wand2,
} from "lucide-react";
import { Link } from "react-router";
import { GithubIcon } from "~/components/site/github-icon";
import {
  TemplateCard,
  type TemplateSummary,
} from "~/components/site/template-card";
import {
  ArrowLink,
  CtaLink,
  SectionHeading,
  StatBlock,
} from "~/components/site/ui";
import { buttonVariants } from "~/components/ui/button";
import templatesData from "~/data/generated/templates.json";
import { GITHUB_URL, SITE_NAME } from "~/lib/site";
import { cn } from "~/lib/utils";

const templates = templatesData.templates as TemplateSummary[];

const harnesses = [
  { name: "OpenCode", detail: "Native `opencode acp`" },
  { name: "Claude Code", detail: "Official ACP adapter" },
  { name: "Google Antigravity", detail: "Native `agy acp`" },
  { name: "Codex", detail: "Official ACP adapter" },
];

const features = [
  {
    icon: Terminal,
    title: "Your own coding agent",
    body: "Connect OpenCode, Claude Code, Google Antigravity or Codex over ACP. Pick any model the harness exposes, sign in through its own Terminal flow, and keep credentials with the harness — never in Framekit.",
  },
  {
    icon: Film,
    title: "HyperFrames projects, natively",
    body: "Every video is a plain HyperFrames project folder with an HTML + GSAP composition. The agent edits real files while Framekit watches, lints, previews and renders them.",
  },
  {
    icon: MonitorPlay,
    title: "Player, timeline and live preview",
    body: "Step frames, scrub a frame-strip timeline, drag and trim clips with snapping, toggle live headless-Chrome preview, and fall back to rendered drafts whenever you want.",
  },
  {
    icon: Layers,
    title: "Typed templates",
    body: "Start from four bundled HyperFrames templates. Fill in brand, copy, colors and media with a typed form; values are baked into the composition and handed to the agent.",
  },
  {
    icon: Mic,
    title: "Local Kokoro voice studio",
    body: "One-click install of Kokoro-82M ONNX, 28 English voices, speed control, cached previews and WAV voiceover clips inserted on the timeline — no Python required.",
  },
  {
    icon: AudioLines,
    title: "Music, audio and skills",
    body: "Import music, tune volume, mute and trim any audio clip, use bundled CC0 loops, and give your agent the bundled HyperFrames skills plus an offline framekit CLI.",
  },
];

const steps = [
  {
    number: "01",
    title: "Connect a harness",
    body: "Framekit detects installed agent CLIs, checks versions, opens Terminal for sign-in, and lists the real models from ACP config options.",
  },
  {
    number: "02",
    title: "Start a project or template",
    body: "Create a blank HyperFrames composition or clone a bundled template with your values baked in. Projects stay as ordinary folders on disk.",
  },
  {
    number: "03",
    title: "Prompt and iterate",
    body: "Chat in the agent dock with references attached. Every edit triggers lint and a debounced draft preview; permissions always show first.",
  },
  {
    number: "04",
    title: "Polish and export",
    body: "Use the timeline, audio inspector, voiceovers and live preview, then export a unique MP4 to renders/ with history and checksums.",
  },
];

const shots = [
  {
    src: "/media/app/agent-dock.png",
    title: "Agent dock",
    body: "Streaming Markdown, tool rows, plans, permission cards, attachments and a searchable model picker.",
  },
  {
    src: "/media/app/templates.png",
    title: "Template gallery",
    body: "Real preview loops, filters, search and typed variable forms that clone straight into a workspace.",
  },
  {
    src: "/media/app/voices.png",
    title: "Voice studio",
    body: "Kokoro install status, searchable voices, previews, speed presets, script composer and voiceover clips.",
  },
  {
    src: "/media/app/skills.png",
    title: "Skills & policy",
    body: "Locked Framekit core and HyperFrames skills, bundled metadata, installed extras and the policy sent to every agent.",
  },
];

export function HomeView() {
  return (
    <>
      <section className="hero-surface relative overflow-hidden border-b border-line">
        <div
          className="pointer-events-none absolute inset-0 grid-overlay"
          aria-hidden="true"
        />
        <div className="site-container relative grid items-center gap-12 pb-20 pt-16 lg:grid-cols-[1.02fr_1fr] lg:gap-14 lg:pt-24">
          <div className="max-w-2xl">
            <div className="eyebrow mb-5">
              <Sparkles className="size-3.5" aria-hidden="true" />
              Native desktop studio · macOS · Windows · Linux
            </div>
            <h1 className="display-title">
              Your coding agent makes the video.
              <span className="block text-ember">Framekit makes it real.</span>
            </h1>
            <p className="mt-6 max-w-xl text-[17px] leading-relaxed text-ink-muted">
              Framekit turns the coding-agent harness you already use into a
              video studio. The agent authors HyperFrames HTML compositions in a
              real project folder while you preview, scrub, edit, add music and
              voiceovers, and export — all locally.
            </p>
            <div className="mt-8 flex flex-wrap items-center gap-3">
              <CtaLink to="/download" className="gap-2">
                <Download className="size-4" aria-hidden="true" />
                Download for desktop
              </CtaLink>
              <Link
                to="/docs"
                className={cn(
                  buttonVariants({ variant: "outline", size: "lg" }),
                  "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
                )}
              >
                Read the quickstart
                <ArrowRight className="size-4" aria-hidden="true" />
              </Link>
              <a
                href={GITHUB_URL}
                target="_blank"
                rel="noreferrer noopener"
                className="inline-flex h-10 items-center gap-2 rounded-lg px-2 text-sm font-medium text-ink-muted no-underline transition-colors hover:text-ink"
              >
                <GithubIcon className="size-4" />
                Source on GitHub
              </a>
            </div>
            <div className="mt-8 flex flex-wrap gap-2">
              <span className="chip chip-accent">
                <ShieldCheck className="size-3" aria-hidden="true" />{" "}
                Local-first
              </span>
              <span className="chip">Bring your own harness</span>
              <span className="chip">Offline framekit CLI</span>
              <span className="chip chip-mint">HyperFrames native</span>
            </div>
            <div className="mt-10 grid max-w-lg grid-cols-2 gap-x-8 gap-y-5 border-t border-line pt-6 sm:grid-cols-4">
              <StatBlock value="4" label="ACP harnesses" />
              <StatBlock value="4" label="Bundled templates" />
              <StatBlock value="28" label="English voices" />
              <StatBlock value="0" label="Accounts or telemetry" />
            </div>
          </div>

          <div className="relative">
            <div className="stage-frame stage-grid-bg p-2.5 sm:p-3.5">
              <div className="flex items-center justify-between px-2 pb-2.5">
                <div className="flex items-center gap-1.5">
                  <span className="size-2 rounded-full bg-ember/80" />
                  <span className="size-2 rounded-full bg-[var(--fk-color-warning)]/70" />
                  <span className="size-2 rounded-full bg-[var(--fk-color-success)]/70" />
                </div>
                <span className="font-mono text-[10px] uppercase tracking-[0.18em] text-ink-faint">
                  {SITE_NAME} · workspace
                </span>
                <span className="chip chip-mint">Preview ready</span>
              </div>
              <div className="overflow-hidden rounded-[12px] border border-line">
                <img
                  src="/media/app/live-preview.png"
                  alt="Framekit workspace showing a live preview of a template composition, transport controls, timeline dock and the Projects rail"
                  width={1440}
                  height={900}
                  className="block h-auto w-full"
                />
              </div>
            </div>
            <div className="absolute -bottom-5 -left-3 hidden w-[54%] rotate-[-2deg] overflow-hidden rounded-xl border border-line-strong bg-stage shadow-2xl sm:block">
              <img
                src="/media/app/template-detail.png"
                alt="Framekit template gallery with the Launch Promo template selected"
                width={1440}
                height={900}
                className="block h-auto w-full"
              />
            </div>
          </div>
        </div>
      </section>

      <section className="border-b border-line bg-surface/60">
        <div className="site-container py-8">
          <p className="mb-4 font-mono text-[10.5px] uppercase tracking-[0.18em] text-ink-faint">
            Works with the coding agents you already have
          </p>
          <div className="grid gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
            {harnesses.map((harness) => (
              <div
                key={harness.name}
                className="panel flex items-center justify-between gap-3 px-4 py-3"
              >
                <span className="text-sm font-semibold text-ink">
                  {harness.name}
                </span>
                <span className="font-mono text-[10.5px] text-ink-faint">
                  {harness.detail}
                </span>
              </div>
            ))}
          </div>
        </div>
      </section>

      <section className="site-container py-20 sm:py-24">
        <div className="flex flex-col gap-4 md:flex-row md:items-end md:justify-between">
          <SectionHeading
            eyebrow="Built for agent-made video"
            title="A studio around your agent, not another closed editor."
            description="The agent works in files you own. Framekit supplies the preview, timeline, voice, audio, skills and validation that turn a folder of HTML into a finished video."
          />
          <ArrowLink to="/docs">Explore the docs</ArrowLink>
        </div>
        <div className="mt-12 grid gap-4 md:grid-cols-2 lg:grid-cols-3">
          {features.map((feature) => {
            const Icon = feature.icon;
            return (
              <article
                key={feature.title}
                className="panel panel-hover flex flex-col gap-4 p-5"
              >
                <span className="icon-tile">
                  <Icon className="size-[18px]" aria-hidden="true" />
                </span>
                <h3 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">
                  {feature.title}
                </h3>
                <p className="text-sm leading-relaxed text-ink-muted">
                  {feature.body}
                </p>
              </article>
            );
          })}
        </div>
      </section>

      <section className="border-y border-line bg-surface/50">
        <div className="site-container py-20 sm:py-24">
          <SectionHeading
            eyebrow="How it works"
            title="From prompt to export in four moves."
            align="center"
          />
          <div className="mt-12 grid gap-4 md:grid-cols-2 lg:grid-cols-4">
            {steps.map((step) => (
              <article
                key={step.number}
                className="panel flex flex-col gap-3 p-5"
              >
                <span className="font-mono text-[11px] tracking-[0.16em] text-ember">
                  {step.number}
                </span>
                <h3 className="text-base font-semibold text-ink">
                  {step.title}
                </h3>
                <p className="text-sm leading-relaxed text-ink-muted">
                  {step.body}
                </p>
              </article>
            ))}
          </div>
        </div>
      </section>

      <section className="site-container py-20 sm:py-24">
        <div className="flex flex-col gap-4 md:flex-row md:items-end md:justify-between">
          <SectionHeading
            eyebrow="Inside the app"
            title="Real screens from the desktop studio."
            description="These are actual headless captures from the Rune app — no mockups. Switch to light mode in the header to see the matching light theme."
          />
          <ArrowLink to="/docs">See every feature</ArrowLink>
        </div>
        <div className="mt-12 grid gap-5 md:grid-cols-2">
          {shots.map((shot, index) => (
            <figure
              key={shot.src}
              className={cn(
                "panel overflow-hidden",
                index === 0 && "md:col-span-2",
              )}
            >
              <div className="stage-grid-bg p-2.5">
                <img
                  src={shot.src}
                  alt={shot.title}
                  width={1440}
                  height={900}
                  loading="lazy"
                  className="block h-auto w-full rounded-[10px] border border-line"
                />
              </div>
              <figcaption className="flex flex-col gap-1 border-t border-line px-5 py-4 sm:flex-row sm:items-center sm:justify-between sm:gap-6">
                <span className="text-sm font-semibold text-ink">
                  {shot.title}
                </span>
                <span className="text-[13px] leading-relaxed text-ink-muted sm:max-w-xl sm:text-right">
                  {shot.body}
                </span>
              </figcaption>
            </figure>
          ))}
        </div>
      </section>

      <section className="border-y border-line bg-surface/50">
        <div className="site-container py-20 sm:py-24">
          <div className="flex flex-col gap-4 md:flex-row md:items-end md:justify-between">
            <SectionHeading
              eyebrow="Templates"
              title="Start from a real composition, not a blank page."
              description="Four original HyperFrames templates ship with Framekit. Every preview below is rendered from the bundled project."
            />
            <ArrowLink to="/templates">Browse templates</ArrowLink>
          </div>
          <div className="mt-12 grid gap-5 md:grid-cols-2">
            {templates.slice(0, 4).map((template, index) => (
              <TemplateCard
                key={template.id}
                template={template}
                featured={index === 0}
              />
            ))}
          </div>
        </div>
      </section>

      <section className="site-container py-20 sm:py-24">
        <div className="grid gap-6 lg:grid-cols-[1.1fr_0.9fr]">
          <div className="panel relative overflow-hidden p-7 sm:p-10">
            <div className="eyebrow mb-4">
              <ShieldCheck className="size-3.5" aria-hidden="true" />
              Local-first by design
            </div>
            <h2 className="section-title max-w-lg">
              Your projects, credentials and renders stay yours.
            </h2>
            <p className="mt-4 max-w-xl text-[15px] leading-relaxed text-ink-muted">
              No Framekit account, no cloud render queue and no telemetry. Agent
              harnesses own their sign-in and tokens; Framekit only talks to
              them over ACP. Projects are ordinary folders with `.framekit`
              metadata, and the agent-facing CLI works offline.
            </p>
            <ul className="mt-6 grid gap-2.5 text-sm text-ink-muted sm:grid-cols-2">
              {[
                "Credentials stay with each harness",
                "Logs and diagnostics redact emails and tokens",
                "Checksum-verified component downloads",
                "Explicit permissions for every agent tool call",
              ].map((item) => (
                <li key={item} className="flex items-start gap-2">
                  <Check
                    className="mt-0.5 size-3.5 shrink-0 text-mint"
                    aria-hidden="true"
                  />
                  <span>{item}</span>
                </li>
              ))}
            </ul>
          </div>
          <div className="flex flex-col justify-between gap-6 rounded-2xl border border-line bg-stage p-7 text-[var(--fk-color-text)] sm:p-10">
            <div>
              <div className="eyebrow mb-4">
                <Wand2 className="size-3.5" aria-hidden="true" />
                Ready when you are
              </div>
              <h2 className="text-[clamp(1.7rem,3vw,2.3rem)] font-bold leading-[1.06] tracking-[-0.03em]">
                Bring the agent. Keep the workflow.
              </h2>
              <p className="mt-4 max-w-md text-[15px] leading-relaxed text-ink-muted">
                Download Framekit, connect a harness, install the video engine
                when you first render, and start from a template or a blank
                project.
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <Link
                to="/download"
                className={cn(
                  buttonVariants({ size: "lg" }),
                  "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
                )}
              >
                <Download className="size-4" aria-hidden="true" />
                Get Framekit
              </Link>
              <Link
                to="/docs"
                className="inline-flex h-10 items-center gap-2 rounded-lg border border-line px-4 text-sm font-semibold text-ink no-underline transition-colors hover:border-line-strong"
              >
                Read the docs
                <ArrowRight className="size-4" aria-hidden="true" />
              </Link>
            </div>
            <div className="flex flex-wrap gap-2 font-mono text-[10.5px] text-ink-faint">
              <span className="chip">
                <Timer className="size-3" aria-hidden="true" /> Build locally
              </span>
              <span className="chip">
                <Puzzle className="size-3" aria-hidden="true" /> Bundled skills
              </span>
              <span className="chip">
                <Clapperboard className="size-3" aria-hidden="true" />{" "}
                HyperFrames renders
              </span>
            </div>
          </div>
        </div>
      </section>
    </>
  );
}
