import { Play } from "lucide-react";

export interface TemplateSummary {
  id: string;
  name: string;
  tagline: string;
  description: string;
  version: string;
  aspect: string;
  fps: number;
  duration: number;
  tags: string[];
  cover: string;
  preview: string;
  variableCount: number;
  variableLabels: string[];
  capabilities: string[];
  license: string;
}

export function TemplateCard({
  template,
  featured = false,
}: {
  template: TemplateSummary;
  featured?: boolean;
}) {
  return (
    <article
      className={`panel panel-hover group flex flex-col overflow-hidden ${featured ? "lg:col-span-2 lg:flex-row" : ""}`}
    >
      <div
        className={`relative shrink-0 overflow-hidden bg-stage ${featured ? "aspect-video lg:aspect-auto lg:w-[54%]" : "aspect-video"}`}
      >
        <video
          className="h-full w-full object-cover"
          poster={template.cover}
          muted
          loop
          playsInline
          autoPlay
          preload="metadata"
          aria-label={`${template.name} template preview`}
        >
          <source src={template.preview} type="video/mp4" />
        </video>
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-20 bg-gradient-to-t from-black/65 to-transparent" />
        <div className="absolute left-3 top-3 flex items-center gap-1.5">
          <span className="chip chip-accent">{template.aspect}</span>
          <span className="chip">{template.fps} fps</span>
          <span className="chip">{template.duration}s</span>
        </div>
        <div className="absolute bottom-3 right-3 flex size-7 items-center justify-center rounded-full border border-white/20 bg-black/50 text-white backdrop-blur">
          <Play className="size-3 translate-x-[1px]" aria-hidden="true" />
        </div>
      </div>
      <div className="flex grow flex-col gap-3 p-5">
        <div className="flex items-start justify-between gap-3">
          <div>
            <h3 className="text-lg font-semibold tracking-[-0.02em] text-ink">
              {template.name}
            </h3>
            <p className="mt-1 text-sm leading-relaxed text-ink-muted">
              {template.tagline}
            </p>
          </div>
          <span className="font-mono text-[10px] text-ink-faint">
            v{template.version}
          </span>
        </div>
        {featured ? (
          <p className="text-sm leading-relaxed text-ink-muted">
            {template.description}
          </p>
        ) : null}
        <div className="flex flex-wrap gap-1.5">
          {template.tags.slice(0, 4).map((tag) => (
            <span key={tag} className="chip">
              {tag}
            </span>
          ))}
          <span className="chip chip-mint">
            {template.variableCount} variables
          </span>
        </div>
        {featured && template.variableLabels.length > 0 ? (
          <p className="mt-auto font-mono text-[11px] leading-relaxed text-ink-faint">
            Customize: {template.variableLabels.slice(0, 5).join(" · ")}
            {template.variableLabels.length > 5 ? " · …" : ""}
          </p>
        ) : null}
      </div>
    </article>
  );
}
