import { env } from "cloudflare:workers";

import { DEFAULT_API_ORIGIN } from "./site";

export function apiOrigin(): string {
  const configured = (env as { API_ORIGIN?: string }).API_ORIGIN;
  if (typeof configured === "string" && configured.trim()) {
    return configured.trim().replace(/\/+$/, "");
  }
  return DEFAULT_API_ORIGIN;
}
