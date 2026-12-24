// Live scrub preview gate benchmark (Phase 8b). See docs/live-preview.md.
import { main } from "../services/runtime/src/live/bench.ts";

process.exit(await main(process.argv.slice(2)));
