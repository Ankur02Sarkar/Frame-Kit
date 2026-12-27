import {
  isRouteErrorResponse,
  Link,
  Links,
  Meta,
  Outlet,
  Scripts,
  ScrollRestoration,
} from "react-router";

import type { Route } from "./+types/root";
import "./app.css";
import { SiteFooter, SiteHeader } from "~/components/site/site-chrome";
import { THEME_BOOTSTRAP_SCRIPT } from "~/components/site/theme-toggle";
import { GITHUB_URL, SITE_NAME } from "~/lib/site";

export const meta: Route.MetaFunction = () => [
  { title: SITE_NAME },
  {
    name: "description",
    content:
      "Framekit is a desktop studio for making videos with your coding agent: preview, timeline, templates, voiceovers and export on your computer.",
  },
];

export const links: Route.LinksFunction = () => [
  { rel: "icon", href: "/favicon.ico", sizes: "any" },
  { rel: "icon", type: "image/png", href: "/app-icon-512.png" },
  { rel: "apple-touch-icon", href: "/app-icon-512.png" },
];

export function Layout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" data-theme="dark" className="dark" suppressHydrationWarning>
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta name="theme-color" content="#0B0D10" />
        <meta name="color-scheme" content="dark light" />
        <Meta />
        <Links />
        {/* biome-ignore lint/security/noDangerouslySetInnerHtml: static pre-paint theme bootstrap; no user input */}
        <script dangerouslySetInnerHTML={{ __html: THEME_BOOTSTRAP_SCRIPT }} />
      </head>
      <body>
        {children}
        <ScrollRestoration />
        <Scripts />
      </body>
    </html>
  );
}

export default function App() {
  return (
    <div className="flex min-h-svh flex-col bg-background text-foreground">
      <a
        href="#main-content"
        className="sr-only z-[100] rounded-md bg-primary px-3 py-2 text-sm font-semibold text-primary-foreground focus:not-sr-only focus:fixed focus:left-4 focus:top-4"
      >
        Skip to content
      </a>
      <SiteHeader />
      <main id="main-content" className="flex-1">
        <Outlet />
      </main>
      <SiteFooter />
    </div>
  );
}

export function ErrorBoundary({ error }: Route.ErrorBoundaryProps) {
  let message = "Something went wrong";
  let details = "An unexpected error occurred while loading this page.";
  let title = "Error";

  if (isRouteErrorResponse(error)) {
    title = error.status === 404 ? "404" : `Error ${error.status}`;
    message =
      error.status === 404 ? "Page not found" : "This page couldn’t be loaded";
    details =
      error.status === 404
        ? "The page you’re looking for doesn’t exist or has moved."
        : error.statusText || details;
  } else if (error instanceof Error && import.meta.env.DEV) {
    details = error.message;
  }

  return (
    <div className="flex min-h-svh flex-col bg-background text-foreground">
      <SiteHeader />
      <main
        id="main-content"
        className="flex flex-1 items-center justify-center px-5 py-20"
      >
        <div className="panel w-full max-w-xl p-8 sm:p-10">
          <div className="eyebrow mb-3">{title}</div>
          <h1 className="page-title !text-[2.2rem]">{message}</h1>
          <p className="mt-4 text-[15px] leading-relaxed text-ink-muted">
            {details}
          </p>
          <div className="mt-7 flex flex-wrap gap-3 text-sm font-semibold">
            <Link to="/" className="link-arrow no-underline">
              Back to home
            </Link>
            <a
              href={GITHUB_URL}
              className="link-arrow no-underline"
              target="_blank"
              rel="noreferrer noopener"
            >
              Open GitHub
            </a>
          </div>
        </div>
      </main>
      <SiteFooter />
    </div>
  );
}
