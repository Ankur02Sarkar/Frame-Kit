import { bindings, defineConfig } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
  worker: {
    name: "framekit-api",
    compatibilityDate: "2026-10-06",
    entrypoint,
    env: {
      GITHUB_REPO: bindings.text("Ankur02Sarkar/Frame-Kit"),
      GITHUB_TOKEN: bindings.secret(),
    },
  },
});
