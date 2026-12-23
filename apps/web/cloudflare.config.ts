import type { CloudflareConfig } from "cf/config";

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
    entrypoint: "./workers/app.ts",
  },
} satisfies CloudflareConfig;
