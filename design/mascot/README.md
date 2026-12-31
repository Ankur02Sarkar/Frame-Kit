# Scout mascot sheets

The two 1080×1080 WebP sheets in this folder (`scout-directions.webp`,
`scout-reactions.webp`) are the Scout mascot from
[page-mascot](https://www.npmjs.com/package/page-mascot) (MIT © Kamran Ahmed): a 3×3 grid of
look directions and a 3×3 grid of reactions.

`scripts/slice-mascot.mjs` slices both sheets into 18 aligned 128 px PNG cells under
`apps/desktop/resources/mascot/` (one shared crop rectangle per 360 px cell, so the head does
not jitter between frames). Regenerate from the repo root on macOS (uses `sips` to decode the
WebP sheets):

```bash
node scripts/slice-mascot.mjs
```

The desktop app embeds the PNG cells with `include_bytes!` in `apps/desktop/src/agent_mascot.rs`
and preloads them through Rune's `ImageCache` at state bootstrap.
