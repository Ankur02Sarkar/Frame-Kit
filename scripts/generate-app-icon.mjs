#!/usr/bin/env node
// Generates the original Framekit app icon (PNG + PNG-in-ICO; ICNS via iconutil on macOS).
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "apps/desktop/icons");
mkdirSync(outDir, { recursive: true });

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i += 1) {
    c ^= buf[i];
    for (let k = 0; k < 8; k += 1) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([len, body, crc]);
}
function encodePng(width, height, rgba) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y += 1) {
    raw[y * (width * 4 + 1)] = 0;
    rgba.copy(raw, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4);
  }
  return Buffer.concat([
    signature,
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
function roundedRectSdf(x, y, cx, cy, hw, hh, r) {
  const dx = Math.abs(x - cx) - (hw - r);
  const dy = Math.abs(y - cy) - (hh - r);
  return (
    Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) +
    Math.min(Math.max(dx, dy), 0) -
    r
  );
}
function blend(dst, color, alpha) {
  if (alpha <= 0) return;
  const a = Math.min(1, Math.max(0, alpha));
  dst[0] = Math.round(dst[0] * (1 - a) + color[0] * a);
  dst[1] = Math.round(dst[1] * (1 - a) + color[1] * a);
  dst[2] = Math.round(dst[2] * (1 - a) + color[2] * a);
  dst[3] = Math.round(dst[3] * (1 - a) + 255 * a);
}
function makeIcon(size) {
  const rgba = Buffer.alloc(size * 4 * size);
  const s = size / 1024;
  for (let py = 0; py < size; py += 1) {
    for (let px = 0; px < size; px += 1) {
      const x = (px + 0.5) / s;
      const y = (py + 0.5) / s;
      const px4 = [0, 0, 0, 0];
      // Soft drop shadow edge.
      const shadow = roundedRectSdf(x, y + 22, 512, 512, 448, 448, 208);
      blend(
        px4,
        [0, 0, 0],
        Math.min(1, Math.max(0, (18 - shadow) / 36) * 0.35),
      );
      // Rounded ember tile with subtle top-left lighting gradient.
      const tile = roundedRectSdf(x, y, 512, 512, 440, 440, 200);
      const tileAlpha = Math.min(1, Math.max(0, 1 - tile / 1.2));
      const light = Math.max(0, 1 - Math.hypot(x - 300, y - 240) / 820);
      const color = [
        Math.round(176 + light * 58),
        Math.round(58 + light * 28),
        Math.round(33 + light * 20),
      ];
      blend(px4, color, tileAlpha);
      // Subtle inner highlight border.
      const inset = roundedRectSdf(x, y, 512, 512, 416, 416, 182);
      blend(
        px4,
        [255, 218, 196],
        Math.min(0.16, Math.max(0, 1 - Math.abs(inset) / 5) * 0.16) * tileAlpha,
      );
      // Cream "F" bars.
      const cream = [255, 246, 233];
      let glyph = roundedRectSdf(x, y, 356, 515, 58, 236, 26);
      for (const [cx, cy, hw, hh] of [
        [512, 320, 214, 54],
        [470, 512, 166, 52],
      ]) {
        glyph = Math.min(glyph, roundedRectSdf(x, y, cx, cy, hw, hh, 24));
      }
      const glyphAlpha = Math.min(1, Math.max(0, 1 - glyph / 1.4));
      blend(px4, [0, 0, 0], glyphAlpha * 0.12);
      blend(px4, cream, Math.min(1, Math.max(0, 1 - (glyph - 5) / 1.4)));
      // Small mint play accent in lower right.
      const cx = 610;
      const cy = 715;
      const dx = x - cx;
      const dy = y - cy;
      const insideTri =
        dy >= -62 &&
        dy <= 62 &&
        Math.abs(dx) <= (62 - Math.abs(dy)) * 0.92 &&
        dx >= -40;
      if (insideTri) {
        const soft = Math.min(
          1,
          Math.max(
            0,
            Math.min(
              62 - Math.abs(dy),
              (62 - Math.abs(dy)) * 0.92 - Math.abs(dx),
            ) + 1,
          ),
        );
        blend(px4, [47, 190, 170], Math.min(1, soft));
      }
      const i = (py * size + px) * 4;
      rgba[i] = px4[0];
      rgba[i + 1] = px4[1];
      rgba[i + 2] = px4[2];
      rgba[i + 3] = px4[3];
    }
  }
  return encodePng(size, size, rgba);
}

function makeIco(png256) {
  const header = Buffer.alloc(6 + 16);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(1, 4);
  header[6] = 0; // 256
  header[7] = 0;
  header[8] = 0;
  header[9] = 0;
  header.writeUInt16LE(1, 10);
  header.writeUInt16LE(32, 12);
  header.writeUInt32LE(png256.length, 14);
  header.writeUInt32LE(22, 18);
  return Buffer.concat([header, png256]);
}

const png1024 = makeIcon(1024);
const png512 = makeIcon(512);
const png256 = makeIcon(256);
writeFileSync(join(outDir, "framekit.png"), png1024);
writeFileSync(join(outDir, "framekit.ico"), makeIco(png256));

// macOS .icns via sips + iconutil when available.
try {
  const iconset = join(outDir, "framekit.iconset");
  rmSync(iconset, { recursive: true, force: true });
  mkdirSync(iconset, { recursive: true });
  const src = join(outDir, "framekit.png");
  for (const [name, px] of [
    ["icon_16x16.png", 16],
    ["icon_16x16@2x.png", 32],
    ["icon_32x32.png", 32],
    ["icon_32x32@2x.png", 64],
    ["icon_128x128.png", 128],
    ["icon_128x128@2x.png", 256],
    ["icon_256x256.png", 256],
    ["icon_256x256@2x.png", 512],
    ["icon_512x512.png", 512],
    ["icon_512x512@2x.png", 1024],
  ]) {
    execFileSync(
      "sips",
      ["-z", String(px), String(px), src, "--out", join(iconset, name)],
      {
        stdio: "ignore",
      },
    );
  }
  execFileSync(
    "iconutil",
    ["-c", "icns", iconset, "-o", join(outDir, "framekit.icns")],
    {
      stdio: "ignore",
    },
  );
  rmSync(iconset, { recursive: true, force: true });
} catch {
  // ICNS is optional outside macOS; CI can generate it on macOS.
}
writeFileSync(join(outDir, "framekit-512.png"), png512);
console.log(
  `wrote app icons to ${outDir}${existsSync(join(outDir, "framekit.icns")) ? " (png, ico, icns)" : " (png, ico)"}`,
);
