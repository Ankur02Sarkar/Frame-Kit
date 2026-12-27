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
    body: "Each card plays a preview rendered from the template, with its aspect ratio, frame rate and length.",
  },
  {
    icon: SlidersHorizontal,
    title: "Fill in the form",
    body: "Enter text, colors, numbers, toggles, choices, links and media with validation, defaults and inline errors.",
  },
  {
    icon: Layers,
    title: "Create the project",
    body: "Framekit copies the template, adds your media and fills your values into the project files.",
  },
  {
    icon: Check,
    title: "Ask your agent",
    body: "The new project opens with the template prompt ready in the composer, and your values are included in the agent's context.",
  },
  {
    icon: Download,
    title: "Refine and export",
    body: "Ask for changes, adjust timing or audio on the timeline, add a voiceover, preview live and export an MP4.",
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
            Start from a ready-made template.
          </h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Four templates ship with Framekit. Each is a complete project with
            local fonts and graphics, a cover image and a rendered preview. Fill
            in the form, then let your agent customize it.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">16:9 · 9:16 · 1:1</span>
            <span className="chip">Local fonts + graphics</span>
            <span className="chip">Simple forms</span>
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
            title="Fill in a form, get a project ready for your agent."
            description="Templates are ordinary projects. Framekit copies one, adds your values and records what you chose."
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
            <span className="chip">Four templates</span>
            <span className="chip">Local fonts and graphics</span>
            <span className="chip">Your media stays local</span>
            <span className="chip">Offline previews</span>
          </div>
        </div>
      </section>
    </>
  );
}
