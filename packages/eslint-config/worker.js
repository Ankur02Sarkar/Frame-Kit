import globals from "globals";
import { config as baseConfig } from "./base.js";

/**
 * A shared ESLint configuration for Cloudflare Workers.
 *
 * @type {import("eslint").Linter.Config[]} */
export const config = [
  ...baseConfig,
  {
    languageOptions: {
      globals: {
        ...globals.worker,
        ...globals.node,
      },
    },
  },
  {
    ignores: [".cloudflare/**"],
  },
];
