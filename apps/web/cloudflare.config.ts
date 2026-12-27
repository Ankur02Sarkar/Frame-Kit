import { bindings, type CloudflareConfig } from "cf/config";

export default {
  worker: {
    name: "framekit-web",
    compatibilityDate: "2026-12-17",
    observability: {
      enabled: true,
      logs: {
        enabled: true,
      },
      traces: {
        enabled: true,
        headSamplingRate: 0.05,
      },
      issues: {
        enabled: true,
      },
    },
    env: {
      API_ORIGIN: bindings.text(
        process.env.FRAMEKIT_API_ORIGIN?.trim() || "http://127.0.0.1:8787",
      ),
    },
    entrypoint: "./workers/app.ts",
  },
} satisfies CloudflareConfig;
