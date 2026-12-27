# 0020 — Website, README and docs copy rules

## Context

Framekit's marketing site, README and feature guides were written alongside the engineering work
and carried internal engine names, phase numbers, implementation details, stale Skills UI claims
and promotional slogans. Users need plain product information: what the app does, how to install
it, how to use it, and how to develop, package, release and deploy it.

## Decision

1. **Public copy is plain and factual.** Website pages, metadata, footer, README and app/runtime
   READMEs use short sentences and concrete steps. No slogans, hype words or meta commentary about
   the site itself.
2. **No internal implementation details or phase history in public copy.** Website copy, README
   and user-facing guides never name the underlying render engine or mention development phases,
   RPC hosts, lockfiles, skill UIDs, CLI internals or benchmark gates.
3. **User guide, not engineering log.** `/docs` is a user guide covering install, agent connection,
   video engine, agent workflow, templates, timeline, music, voiceovers, live preview, export,
   settings and troubleshooting. The README is a practical guide for install, usage, development,
   packaging/release, website/API deployment and post-deploy checks.
4. **Skills are coming soon.** Marketing and docs do not advertise the Skills screen as available;
   the app sidebar keeps the coming-soon placeholder and its own status.
5. **Technical docs stay accurate.** `docs/*.md` contributor references keep required commands,
   paths and tool names, but drop phase/development-history wording and stale UI claims. ADRs,
   `docs/licenses.md`, `THIRD_PARTY_NOTICES.md` and generated notices keep real names and history
   as legal/architectural records.
6. **Copy guard and rendered checks.**
   - `scripts/check-user-copy.mjs` (`bun run copy:check`) scans desktop views, template display
     metadata, website source, READMEs and contributor docs for engine names, phase language and
     an explicit hype-phrase list (engine names are allowed in technical `docs/*.md`, legal docs
     and ADRs).
   - `apps/web/test/web.test.tsx` renders every view and the site chrome and asserts no banned
     copy; `/legal/licenses` notice entries remain exempt.
   - `scripts/web-qa.mjs` checks rendered page text for the same banned phrases on every live
     route (except `/legal/licenses`) and writes reviewed screenshots and `qa-report.json` to
     `docs/snapshots/web/`.
7. **Website captures are current.** `scripts/sync-web-assets.mjs` uses current reviewed desktop
   captures from `docs/snapshots/ui-fixes/`; the obsolete Skills screenshot was removed and
   replaced by a timeline capture. Template taglines, descriptions and starting prompts were
   rewritten in plain language.

## Consequences

- New public strings with engine names, phase language or hype phrases fail `bun run copy:check`,
  the website rendered-copy test and/or website QA.
- README and docs stay useful to users and new contributors without reading development history.
- Legal attribution remains complete in notices, `/legal/licenses`, Settings → Licenses and ADRs.
