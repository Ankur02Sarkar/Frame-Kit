#!/usr/bin/env node
// Dev/package entry point for the agent-facing `framekit` CLI.
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const built = join(root, "dist", "cli", "main.js");
const source = join(root, "src", "cli", "main.ts");
const entry = existsSync(built) ? built : source;
const mod = await import(pathToFileURL(entry).href);
const code = await mod.main(process.argv.slice(2));
process.exitCode = code;
