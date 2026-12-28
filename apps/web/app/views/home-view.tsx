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
  { name: "OpenCode", detail: "Native ACP" },
  { name: "Claude Code", detail: "ACP adapter" },
  { name: "Google Antigravity", detail: "Native ACP" },
  { name: "Codex", detail: "ACP adapter" },
];

const features = [
  {
    icon: Terminal,
    title: "Your own coding agent",
    body: "Connect OpenCode, Claude Code, Google Antigravity or Codex. Choose any model the agent offers, sign in through the agent's own Terminal flow, and keep credentials with the agent, never in Framekit.",
  },
  {
    icon: Film,
    title: "Projects are folders",
    body: "Each project is a folder of HTML, styles, scripts and media that your agent edits directly. Framekit watches the folder, checks it for problems and renders a preview.",
  },
  {
    icon: MonitorPlay,
    title: "Player, timeline and live preview",
    body: "Step frame by frame, scrub the timeline, drag and trim clips with snapping, and switch on live preview when you want faster feedback.",
  },
  {
    icon: Layers,
    title: "Templates with forms",
    body: "Start from one of four bundled templates. Fill in text, colors, numbers and media; Framekit creates a project with your values filled in and passes them to the agent.",
  },
  {
    icon: Mic,
    title: "Local voiceovers",
    body: "Install the Kokoro voice model in one click, pick from 28 English voices, preview takes and add generated voiceovers to the timeline. No Python required.",
  },
  {
    icon: AudioLines,
    title: "Music, audio and timeline editing",
    body: "Import music, adjust volume, mute and trim clips, use the bundled loops, and edit video clips directly on the timeline with undo and redo.",
  },
];

const steps = [
  {
    number: "01",
    title: "Connect your agent",
    body: "Framekit finds installed agent tools, checks their versions and opens Terminal when you need to sign in. Available models come from the agent itself.",
  },
  {
    number: "02",
    title: "Start a project or template",
    body: "Create an empty project or clone a template with your values filled in. Projects are ordinary folders on disk.",
  },
  {
    number: "03",
    title: "Describe what you want",
    body: "Chat with your agent in the dock, attach references and approve tool permissions. Changes are checked and a new preview renders in the background.",
  },
  {
    number: "04",
    title: "Polish and export",
    body: "Adjust clips, music and voiceovers on the timeline, preview live, then export an MP4 to the project's renders folder.",
  },
];

const shots = [
  {
    src: "/media/app/agent-dock.png",
    title: "Agent dock",
    body: "Chat with your agent, review plans and tool calls, approve permissions, attach references and pick a model.",
  },
  {
    src: "/media/app/templates.png",
    title: "Templates",
    body: "Preview all four templates, fill in a form and create a project ready for your agent.",
  },
  {
    src: "/media/app/voices.png",
    title: "Voices",
    body: "Install the voice model, preview voices, pick a default speed and generate a voiceover for the timeline.",
  },
  {
    src: "/media/app/timeline.png",
    title: "Timeline",
    body: "Frame strip, tracks and clip editing, with selection tools that pass context to your agent.",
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
              Desktop video studio · macOS · Windows · Linux
            </div>
            <h1 className="display-title">
              Make videos with your coding agent.
              <span className="block text-ember">
                Preview, edit and export on your desktop.
              </span>
            </h1>
            <p className="mt-6 max-w-xl text-[17px] leading-relaxed text-ink-muted">
              Framekit connects to the coding agent you already use, opens a
              private project it can edit, and gives you a player, timeline,
              templates, music, voiceovers and export in one desktop app.
            </p>
            <div className="mt-8 flex flex-wrap items-center gap-3">
              <CtaLink to="/download" className="gap-2">
                <Download className="size-4" aria-hidden="true" />
                Download Framekit
              </CtaLink>
              <Link
                to="/docs"
                className={cn(
                  buttonVariants({ variant: "outline", size: "lg" }),
                  "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
                )}
              >
                Read the docs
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
              <span className="chip">Bring your own agent</span>
              <span className="chip">Built-in templates</span>
              <span className="chip chip-mint">Local voiceovers</span>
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
            Works with the coding agents you already use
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
            eyebrow="Features"
            title="What Framekit handles"
            description="Your agent edits the project files. Framekit gives you the tools around it: preview, timeline, templates, audio, checks and export."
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
            title="How it works"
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
            title="Screens from the desktop app"
            description="Screenshots from Framekit in dark mode. Use the theme switch in the header to see the light theme."
          />
          <ArrowLink to="/docs">Read the guide</ArrowLink>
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
              title="Start from a ready-made template"
              description="Four templates ship with Framekit. Every preview below is rendered from the bundled project."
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
              Local-first
            </div>
            <h2 className="section-title max-w-lg">
              Your projects, credentials and renders stay on your computer.
            </h2>
            <p className="mt-4 max-w-xl text-[15px] leading-relaxed text-ink-muted">
              No Framekit account, no cloud render queue and no telemetry. Each
              agent handles its own sign-in and tokens; Framekit never reads
              them. Projects are ordinary folders with a small `.framekit`
              metadata folder.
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
                Get started
              </div>
              <h2 className="text-[clamp(1.7rem,3vw,2.3rem)] font-bold leading-[1.06] tracking-[-0.03em]">
                Install Framekit and connect your agent.
              </h2>
              <p className="mt-4 max-w-md text-[15px] leading-relaxed text-ink-muted">
                Download Framekit, connect your agent, install the video engine
                when you first preview, and start from a template or an empty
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
                Download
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
                <Timer className="size-3" aria-hidden="true" /> Local desktop
                app
              </span>
              <span className="chip">
                <Puzzle className="size-3" aria-hidden="true" /> Four templates
              </span>
              <span className="chip">
                <Clapperboard className="size-3" aria-hidden="true" /> Local
                voiceovers
              </span>
            </div>
          </div>
        </div>
      </section>
    </>
  );
}
