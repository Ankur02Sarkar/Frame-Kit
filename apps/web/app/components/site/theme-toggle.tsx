"use client";

import { Moon, Sun } from "lucide-react";

const STORAGE_KEY = "framekit-theme";

function toggleTheme() {
  const root = document.documentElement;
  const current = root.dataset.theme === "light" ? "light" : "dark";
  const next = current === "dark" ? "light" : "dark";
  root.dataset.theme = next;
  root.classList.toggle("dark", next === "dark");
  try {
    window.localStorage.setItem(STORAGE_KEY, next);
  } catch {
    // Storage may be unavailable in private browsing; toggling still works for this page.
  }
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    const computed = getComputedStyle(root)
      .getPropertyValue("--fk-color-bg")
      .trim();
    if (computed) meta.setAttribute("content", computed);
  }
}

export function ThemeToggle() {
  return (
    <button
      type="button"
      onClick={toggleTheme}
      className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-line bg-surface text-ink-muted transition-colors hover:border-line-strong hover:text-ink"
      aria-label="Toggle color theme"
      title="Toggle color theme"
    >
      <Sun className="theme-icon-sun size-4" aria-hidden="true" />
      <Moon className="theme-icon-moon size-4" aria-hidden="true" />
    </button>
  );
}

export const THEME_BOOTSTRAP_SCRIPT = `
(function () {
  try {
    var stored = localStorage.getItem("${STORAGE_KEY}");
    var prefersLight = window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches;
    var theme = stored === "light" || stored === "dark" ? stored : (prefersLight ? "light" : "dark");
    var root = document.documentElement;
    root.dataset.theme = theme;
    root.classList.toggle("dark", theme === "dark");
  } catch (e) {}
})();
`;
