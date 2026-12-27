import { ExternalLink, Scale, ShieldCheck } from "lucide-react";

import { GITHUB_URL } from "~/lib/site";

interface LicenseEntry {
  name: string;
  version: string;
  license: string;
  source: string;
}

interface LicenseSection {
  title: string;
  entries: LicenseEntry[];
}

interface LicenseNotices {
  schemaVersion: number;
  sections: LicenseSection[];
}

function slugify(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)/g, "");
}

export function LicensesView({ notices }: { notices: LicenseNotices }) {
  const total = notices.sections.reduce(
    (sum, section) => sum + section.entries.length,
    0,
  );
  return (
    <>
      <section className="hero-surface border-b border-line">
        <div className="site-container py-16 sm:py-20">
          <div className="eyebrow mb-4">
            <Scale className="size-3.5" aria-hidden="true" />
            Legal
          </div>
          <h1 className="page-title max-w-3xl">Third-party licenses.</h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Framekit is built on open-source software, bundled skills, fonts and
            components. This page mirrors the notices bundled in the desktop app
            and is generated from the repository’s license manifest and Cargo
            metadata — {total} entries across {notices.sections.length}{" "}
            sections.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">
              Generated from packaging/licenses.json
            </span>
            <a
              href={`${GITHUB_URL}/blob/main/THIRD_PARTY_NOTICES.md`}
              target="_blank"
              rel="noreferrer noopener"
              className="chip"
            >
              THIRD_PARTY_NOTICES.md{" "}
              <ExternalLink className="size-3" aria-hidden="true" />
            </a>
          </div>
        </div>
      </section>

      <div className="site-container py-12 sm:py-16">
        <div className="grid gap-10 lg:grid-cols-[240px_minmax(0,1fr)]">
          <aside className="lg:sticky lg:top-24 lg:self-start">
            <nav aria-label="License sections" className="panel p-4">
              <div className="footer-heading mb-2 px-2">Sections</div>
              <ul className="grid gap-0.5">
                {notices.sections.map((section) => (
                  <li key={section.title}>
                    <a
                      href={`#${slugify(section.title)}`}
                      className="flex items-center justify-between gap-2 rounded-md px-2 py-1.5 text-[13px] leading-snug text-ink-muted no-underline hover:bg-surface-raised hover:text-ink"
                    >
                      <span>{section.title}</span>
                      <span className="font-mono text-[10px] text-ink-faint">
                        {section.entries.length}
                      </span>
                    </a>
                  </li>
                ))}
              </ul>
            </nav>
            <div className="mt-4 rounded-xl border border-line bg-surface-raised p-4 text-xs leading-relaxed text-ink-faint">
              <div className="mb-2 flex items-center gap-2 text-ink-muted">
                <ShieldCheck
                  className="size-3.5 text-mint"
                  aria-hidden="true"
                />
                Local-first note
              </div>
              Chrome for Testing, FFmpeg/FFprobe and the Kokoro model are
              downloaded on demand inside Framekit; they are not redistributed
              in the installer.
            </div>
          </aside>

          <div className="grid min-w-0 gap-8">
            {notices.sections.map((section) => (
              <section
                key={section.title}
                id={slugify(section.title)}
                className="min-w-0 scroll-mt-24"
              >
                <div className="mb-3 flex items-end justify-between gap-4 border-b border-line pb-3">
                  <h2 className="text-xl font-bold tracking-[-0.02em] text-ink">
                    {section.title}
                  </h2>
                  <span className="font-mono text-[11px] text-ink-faint">
                    {section.entries.length} entries
                  </span>
                </div>
                <ul className="grid gap-2">
                  {section.entries.map((entry) => (
                    <li
                      key={`${entry.name}-${entry.version}`}
                      className="panel flex flex-col gap-2 px-4 py-3 sm:flex-row sm:items-start sm:justify-between sm:gap-6"
                    >
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="break-words text-sm font-semibold text-ink">
                            {entry.name}
                          </span>
                          {entry.version ? (
                            <span className="font-mono text-[10.5px] text-ink-faint">
                              {entry.version}
                            </span>
                          ) : null}
                        </div>
                        {entry.source ? (
                          <p className="mt-1 break-words font-mono text-[10.5px] leading-relaxed text-ink-faint">
                            {entry.source}
                          </p>
                        ) : null}
                      </div>
                      <span className="chip shrink-0 self-start sm:self-center">
                        {entry.license}
                      </span>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
        </div>
      </div>
    </>
  );
}
