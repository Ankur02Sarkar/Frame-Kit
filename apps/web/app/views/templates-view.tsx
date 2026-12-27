import {
  Check,
  Download,
  Layers,
  MousePointerClick,
  SlidersHorizontal,
} from "lucide-react";
import { Link } from "react-router";
import {
  TemplateCard,
  type TemplateSummary,
} from "~/components/site/template-card";
import { SectionHeading } from "~/components/site/ui";
import { buttonVariants } from "~/components/ui/button";
import { cn } from "~/lib/utils";

const steps = [
  {
    icon: MousePointerClick,
    title: "Pick a preview",
    body: "Every card loops a real render of the bundled HyperFrames composition, so you know the motion and timing before you start.",
  },
  {
    icon: SlidersHorizontal,
    title: "Fill the typed form",
    body: "Text, long text, colors, numbers, toggles, enums, URLs and media pickers with validation, defaults and inline errors.",
  },
  {
    icon: Layers,
    title: "Clone with values baked in",
    body: "Framekit copies the project, moves chosen media into assets/template, bakes values into index.html and records .framekit/template.json.",
  },
  {
    icon: Check,
    title: "Hand it to your agent",
    body: "The workspace opens with the template prompt prefilled and the chosen values included in the agent context for every edit.",
  },
  {
    icon: Download,
    title: "Refine and export",
    body: "Prompt changes, tweak timing or audio on the timeline, add a voiceover, preview live, and export a unique MP4.",
  },
];

export function TemplatesView({ templates }: { templates: TemplateSummary[] }) {
  return (
    <>
      <section className="hero-surface border-b border-line">
        <div className="site-container py-16 sm:py-20">
          <div className="eyebrow mb-4">
            <Layers className="size-3.5" aria-hidden="true" />
            Templates
          </div>
          <h1 className="page-title max-w-3xl">
            Start from a real HyperFrames composition.
          </h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Four original templates ship with Framekit — each is a complete,
            lint-clean offline HyperFrames project with local fonts, vendored
            GSAP, a cover image and a rendered preview loop. Customize it with a
            typed form, then let your agent restyle or extend it.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">16:9 · 9:16 · 1:1</span>
            <span className="chip">Local fonts + GSAP</span>
            <span className="chip">Typed variable forms</span>
            <span className="chip chip-mint">Included in the app</span>
          </div>
          <div className="mt-8 flex flex-wrap gap-3">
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
              to="/docs#templates"
              className={cn(
                buttonVariants({ variant: "outline", size: "lg" }),
                "h-10 rounded-lg px-4 text-sm font-semibold no-underline",
              )}
            >
              How templates work
            </Link>
          </div>
        </div>
      </section>

      <section className="site-container py-14 sm:py-18">
        <div className="grid gap-5 lg:grid-cols-2">
          {templates.map((template, index) => (
            <TemplateCard
              key={template.id}
              template={template}
              featured={index === 0}
            />
          ))}
        </div>
        {templates.length === 0 ? (
          <div className="panel p-8 text-sm text-ink-muted">
            No template metadata was generated for this build. Run{" "}
            <code className="font-mono text-[12px] text-ink">
              bun run web:assets:sync
            </code>
            .
          </div>
        ) : null}
      </section>

      <section className="border-y border-line bg-surface/50">
        <div className="site-container py-20">
          <SectionHeading
            eyebrow="Template workflow"
            title="Typed variables in, agent-ready project out."
            description="Templates stay ordinary HyperFrames projects. Framekit only adds a typed form, value baking and a record of what was chosen."
          />
          <div className="mt-10 grid gap-4 md:grid-cols-2 lg:grid-cols-5">
            {steps.map((step, index) => {
              const Icon = step.icon;
              return (
                <article
                  key={step.title}
                  className="panel flex flex-col gap-3 p-5"
                >
                  <div className="flex items-center justify-between">
                    <span className="icon-tile size-9">
                      <Icon className="size-[17px]" aria-hidden="true" />
                    </span>
                    <span className="font-mono text-[10.5px] text-ink-faint">
                      0{index + 1}
                    </span>
                  </div>
                  <h3 className="text-base font-semibold text-ink">
                    {step.title}
                  </h3>
                  <p className="text-sm leading-relaxed text-ink-muted">
                    {step.body}
                  </p>
                </article>
              );
            })}
          </div>
          <div className="mt-8 flex flex-wrap gap-3 text-sm">
            <span className="chip">
              Manifest: <code className="font-mono">template.json</code>
            </span>
            <span className="chip">
              Record: <code className="font-mono">.framekit/template.json</code>
            </span>
            <span className="chip">
              Media copied to{" "}
              <code className="font-mono">assets/template/</code>
            </span>
            <span className="chip">Offline fonts + vendored GSAP</span>
          </div>
        </div>
      </section>
    </>
  );
}
