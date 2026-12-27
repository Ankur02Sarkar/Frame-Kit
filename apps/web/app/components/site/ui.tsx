import { ArrowRight } from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "react-router";

import { buttonVariants } from "~/components/ui/button";
import { cn } from "~/lib/utils";

export function SectionHeading({
  eyebrow,
  title,
  description,
  align = "left",
}: {
  eyebrow?: string;
  title: string;
  description?: string;
  align?: "left" | "center";
}) {
  return (
    <div
      className={cn("max-w-2xl", align === "center" && "mx-auto text-center")}
    >
      {eyebrow ? <div className="eyebrow mb-3">{eyebrow}</div> : null}
      <h2 className="section-title">{title}</h2>
      {description ? (
        <p className="mt-4 text-[15.5px] leading-relaxed text-ink-muted">
          {description}
        </p>
      ) : null}
    </div>
  );
}

export function CtaLink({
  to,
  children,
  variant = "primary",
  className,
}: {
  to: string;
  children: ReactNode;
  variant?: "primary" | "outline" | "ghost";
  className?: string;
}) {
  return (
    <Link
      to={to}
      className={cn(
        buttonVariants({
          variant: variant === "primary" ? "default" : variant,
          size: "lg",
        }),
        "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
        className,
      )}
    >
      {children}
    </Link>
  );
}

export function ArrowLink({
  to,
  children,
}: {
  to: string;
  children: ReactNode;
}) {
  return (
    <Link to={to} className="link-arrow text-sm no-underline">
      {children}
      <ArrowRight className="size-4" aria-hidden="true" />
    </Link>
  );
}

export function StatBlock({ value, label }: { value: string; label: string }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="font-mono text-lg font-medium tracking-tight text-ink">
        {value}
      </span>
      <span className="text-xs leading-snug text-ink-faint">{label}</span>
    </div>
  );
}

export function Callout({ children }: { children: ReactNode }) {
  return <div className="callout">{children}</div>;
}
