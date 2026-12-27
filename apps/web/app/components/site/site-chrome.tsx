"use client";

import { Menu, X } from "lucide-react";
import { useState } from "react";
import { Link, NavLink } from "react-router";

import { buttonVariants } from "~/components/ui/button";
import {
  GITHUB_URL,
  ISSUES_URL,
  NAV_LINKS,
  RELEASES_URL,
  SITE_NAME,
  SITE_TAGLINE,
} from "~/lib/site";
import { cn } from "~/lib/utils";
import { GithubIcon } from "./github-icon";
import { ThemeToggle } from "./theme-toggle";

export function SiteHeader() {
  const [open, setOpen] = useState(false);
  return (
    <header className="site-header">
      <div className="site-container flex h-16 items-center justify-between gap-3">
        <Link
          to="/"
          className="flex items-center gap-2.5 rounded-md no-underline"
          aria-label={`${SITE_NAME} home`}
          onClick={() => setOpen(false)}
        >
          <img
            src="/app-icon-512.png"
            alt=""
            width={32}
            height={32}
            className="size-8 rounded-[9px] shadow-sm"
          />
          <span className="text-[17px] font-semibold tracking-[-0.02em] text-ink">
            {SITE_NAME}
          </span>
        </Link>

        <nav aria-label="Primary" className="hidden items-center gap-1 md:flex">
          {NAV_LINKS.map((link) => (
            <NavLink key={link.to} to={link.to} className="nav-link">
              {link.label}
            </NavLink>
          ))}
        </nav>

        <div className="flex items-center gap-1.5">
          <ThemeToggle />
          <a
            href={GITHUB_URL}
            target="_blank"
            rel="noreferrer noopener"
            className="hidden h-9 w-9 items-center justify-center rounded-md border border-line bg-surface text-ink-muted transition-colors hover:border-line-strong hover:text-ink sm:inline-flex"
            aria-label="Framekit on GitHub"
            title="Framekit on GitHub"
          >
            <GithubIcon className="size-4" />
          </a>
          <Link
            to="/download"
            className={cn(
              buttonVariants({ size: "default" }),
              "hidden h-9 rounded-lg px-3.5 text-[13px] font-semibold no-underline sm:inline-flex",
            )}
          >
            Download
          </Link>
          <button
            type="button"
            onClick={() => setOpen((value) => !value)}
            className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-line bg-surface text-ink md:hidden"
            aria-expanded={open}
            aria-controls="mobile-nav"
            aria-label={open ? "Close navigation" : "Open navigation"}
          >
            {open ? (
              <X className="size-4" aria-hidden="true" />
            ) : (
              <Menu className="size-4" aria-hidden="true" />
            )}
          </button>
        </div>
      </div>

      {open ? (
        <div
          id="mobile-nav"
          className="border-t border-line bg-surface md:hidden"
        >
          <nav aria-label="Mobile" className="site-container grid gap-1 py-4">
            {NAV_LINKS.map((link) => (
              <NavLink
                key={link.to}
                to={link.to}
                className="rounded-md px-3 py-2.5 text-[15px] font-medium text-ink-muted no-underline hover:bg-surface-raised hover:text-ink aria-[current=page]:bg-surface-raised aria-[current=page]:text-ink"
                onClick={() => setOpen(false)}
              >
                {link.label}
              </NavLink>
            ))}
            <a
              href={GITHUB_URL}
              target="_blank"
              rel="noreferrer noopener"
              className="flex items-center gap-2 rounded-md px-3 py-2.5 text-[15px] font-medium text-ink-muted no-underline hover:bg-surface-raised hover:text-ink"
            >
              <GithubIcon className="size-4" />
              GitHub
            </a>
            <Link
              to="/download"
              onClick={() => setOpen(false)}
              className={cn(
                buttonVariants({ size: "lg" }),
                "mt-2 h-10 rounded-lg text-sm font-semibold no-underline",
              )}
            >
              Download Framekit
            </Link>
          </nav>
        </div>
      ) : null}
    </header>
  );
}

export function SiteFooter() {
  return (
    <footer className="border-t border-line bg-surface">
      <div className="site-container grid gap-10 py-14 md:grid-cols-[1.5fr_1fr_1fr_1fr]">
        <div className="max-w-xs">
          <Link to="/" className="flex items-center gap-2.5 no-underline">
            <img
              src="/app-icon-512.png"
              alt=""
              width={30}
              height={30}
              className="size-[30px] rounded-[8px]"
            />
            <span className="text-base font-semibold tracking-[-0.02em] text-ink">
              {SITE_NAME}
            </span>
          </Link>
          <p className="mt-3 text-sm leading-relaxed text-ink-muted">
            {SITE_TAGLINE}
          </p>
          <p className="mt-3 font-mono text-[11px] leading-relaxed text-ink-faint">
            Local-first desktop app. Your projects, renders and agent sessions
            stay on your Mac, PC or Linux workstation.
          </p>
        </div>
        <div>
          <div className="footer-heading mb-3">Product</div>
          <ul className="grid gap-2">
            <li>
              <Link to="/download" className="footer-link">
                Download
              </Link>
            </li>
            <li>
              <Link to="/docs" className="footer-link">
                Documentation
              </Link>
            </li>
            <li>
              <Link to="/templates" className="footer-link">
                Templates
              </Link>
            </li>
            <li>
              <Link to="/changelog" className="footer-link">
                Changelog
              </Link>
            </li>
          </ul>
        </div>
        <div>
          <div className="footer-heading mb-3">Resources</div>
          <ul className="grid gap-2">
            <li>
              <a
                href={GITHUB_URL}
                className="footer-link"
                target="_blank"
                rel="noreferrer noopener"
              >
                GitHub repository
              </a>
            </li>
            <li>
              <a
                href={RELEASES_URL}
                className="footer-link"
                target="_blank"
                rel="noreferrer noopener"
              >
                GitHub releases
              </a>
            </li>
            <li>
              <a
                href={ISSUES_URL}
                className="footer-link"
                target="_blank"
                rel="noreferrer noopener"
              >
                Report an issue
              </a>
            </li>
            <li>
              <Link to="/docs#build-from-source" className="footer-link">
                Build from source
              </Link>
            </li>
          </ul>
        </div>
        <div>
          <div className="footer-heading mb-3">Legal</div>
          <ul className="grid gap-2">
            <li>
              <Link to="/legal/licenses" className="footer-link">
                Third-party licenses
              </Link>
            </li>
            <li>
              <a
                href={`${GITHUB_URL}/blob/main/THIRD_PARTY_NOTICES.md`}
                className="footer-link"
                target="_blank"
                rel="noreferrer noopener"
              >
                Notices file
              </a>
            </li>
            <li>
              <Link to="/docs#privacy" className="footer-link">
                Privacy &amp; local-first
              </Link>
            </li>
          </ul>
        </div>
      </div>
      <div className="border-t border-line">
        <div className="site-container flex flex-col gap-2 py-5 text-xs text-ink-faint sm:flex-row sm:items-center sm:justify-between">
          <span>
            © {new Date().getFullYear()} Framekit. Built with Rune +
            HyperFrames.
          </span>
          <span className="font-mono text-[10.5px] tracking-wide">
            Desktop studio · ACP agent harnesses · HyperFrames projects
          </span>
        </div>
      </div>
    </footer>
  );
}
