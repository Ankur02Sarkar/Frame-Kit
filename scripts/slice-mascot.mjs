#!/usr/bin/env node
// Dev tool: slices the two 3x3 Scout mascot sheets in design/mascot/ into 18 aligned 128 px PNG
// cells under apps/desktop/resources/mascot/. One shared crop rectangle (cell-local coordinates)
// is applied to every cell so the head never jitters between frames.
//
// Requires macOS `sips` to decode the source WebP sheets; PNG slicing, downscaling and encoding
// run in plain Node. Run from the repo root: node scripts/slice-mascot.mjs

import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync, inflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const sourceDir = join(root, "design", "mascot");
const outputDir = join(root, "apps", "desktop", "resources", "mascot");
const CELL_EDGE = 360;
const OUT_EDGE = 128;
const PADDING = 12;
const ALPHA_THRESHOLD = 8;

const SHEETS = [
  {
    file: "scout-directions.webp",
    names: [
      "look-up-left",
      "look-up",
      "look-up-right",
      "look-left",
      "look-center",
      "look-right",
      "look-down-left",
      "look-down",
      "look-down-right",
    ],
  },
  {
    file: "scout-reactions.webp",
    names: [
      "react-calm",
      "react-heart",
      "react-sparkle",
      "react-curious",
      "react-star",
      "react-blush",
      "react-sleepy",
      "react-dizzy",
      "react-laugh",
    ],
  },
];

function decodePng(file) {
  const data = readFileSync(file);
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  if (!data.subarray(0, 8).equals(signature))
    throw new Error(`${file}: not a PNG`);
  let offset = 8;
  let width = 0;
  let height = 0;
  let colorType = 0;
  let bitDepth = 0;
  let interlace = 0;
  const idat = [];
  while (offset < data.length) {
    const length = data.readUInt32BE(offset);
    const type = data.toString("ascii", offset + 4, offset + 8);
    const body = data.subarray(offset + 8, offset + 8 + length);
    if (type === "IHDR") {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      bitDepth = body[8];
      colorType = body[9];
      interlace = body[12];
    } else if (type === "IDAT") {
      idat.push(body);
    } else if (type === "IEND") {
      break;
    }
    offset += 12 + length;
  }
  if (bitDepth !== 8 || colorType !== 6 || interlace !== 0) {
    throw new Error(
      `${file}: expected 8-bit RGBA non-interlaced PNG (got depth=${bitDepth} color=${colorType} interlace=${interlace})`,
    );
  }
  const inflated = inflateSync(Buffer.concat(idat));
  const bpp = 4;
  const stride = width * bpp;
  const out = new Uint8Array(width * height * bpp);
  const paeth = (a, b, c) => {
    const p = a + b - c;
    const pa = Math.abs(p - a);
    const pb = Math.abs(p - b);
    const pc = Math.abs(p - c);
    if (pa <= pb && pa <= pc) return a;
    if (pb <= pc) return b;
    return c;
  };
  for (let y = 0; y < height; y += 1) {
    const filter = inflated[y * (stride + 1)];
    const srcRow = y * (stride + 1) + 1;
    const dstRow = y * stride;
    for (let x = 0; x < stride; x += 1) {
      const raw = inflated[srcRow + x];
      const left = x >= bpp ? out[dstRow + x - bpp] : 0;
      const up = y > 0 ? out[dstRow - stride + x] : 0;
      const upLeft = x >= bpp && y > 0 ? out[dstRow - stride + x - bpp] : 0;
      let value = raw;
      if (filter === 1) value = raw + left;
      else if (filter === 2) value = raw + up;
      else if (filter === 3) value = raw + ((left + up) >> 1);
      else if (filter === 4) value = raw + paeth(left, up, upLeft);
      else if (filter !== 0)
        throw new Error(`Unsupported PNG filter ${filter}`);
      out[dstRow + x] = value & 0xff;
    }
  }
  return { width, height, pixels: out };
}

function crc32(buffer) {
  let crc = 0xffffffff;
  for (let i = 0; i < buffer.length; i += 1) {
    crc ^= buffer[i];
    for (let bit = 0; bit < 8; bit += 1) {
      crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type, body) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(body.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, body])), 0);
  return Buffer.concat([length, typeBuf, body, crc]);
}

function encodePng(width, height, rgba) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y += 1) {
    raw[y * (stride + 1)] = 0;
    Buffer.from(rgba.buffer, rgba.byteOffset + y * stride, stride).copy(
      raw,
      y * (stride + 1) + 1,
    );
  }
  return Buffer.concat([
    signature,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", deflateSync(raw, { level: 9 })),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function convertWebp(file) {
  const temp = mkdtempSync(join(tmpdir(), "framekit-mascot-"));
  const out = join(temp, "sheet.png");
  const result = spawnSync(
    "sips",
    ["-s", "format", "png", file, "--out", out],
    {
      encoding: "utf8",
    },
  );
  if (result.status !== 0 || !existsSync(out)) {
    rmSync(temp, { recursive: true, force: true });
    throw new Error(
      `sips failed to decode ${file}: ${result.stderr || result.stdout}`,
    );
  }
  const png = decodePng(out);
  rmSync(temp, { recursive: true, force: true });
  return png;
}

function cellAlphaBounds(sheet, cellX, cellY) {
  const x0 = cellX * CELL_EDGE;
  const y0 = cellY * CELL_EDGE;
  let minX = CELL_EDGE;
  let minY = CELL_EDGE;
  let maxX = -1;
  let maxY = -1;
  for (let y = 0; y < CELL_EDGE; y += 1) {
    for (let x = 0; x < CELL_EDGE; x += 1) {
      const alpha = sheet.pixels[((y0 + y) * sheet.width + (x0 + x)) * 4 + 3];
      if (alpha > ALPHA_THRESHOLD) {
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
    }
  }
  return { minX, minY, maxX, maxY };
}

function sliceCell(sheet, cellX, cellY, crop, outEdge) {
  const scale = crop.side / outEdge;
  const originX = cellX * CELL_EDGE + crop.x;
  const originY = cellY * CELL_EDGE + crop.y;
  const out = new Uint8Array(outEdge * outEdge * 4);
  const sample = (x, y) => {
    const offset = ((originY + y) * sheet.width + (originX + x)) * 4;
    return [
      sheet.pixels[offset],
      sheet.pixels[offset + 1],
      sheet.pixels[offset + 2],
      sheet.pixels[offset + 3],
    ];
  };
  for (let dy = 0; dy < outEdge; dy += 1) {
    const sy0 = dy * scale;
    const sy1 = (dy + 1) * scale;
    const py0 = Math.floor(sy0);
    const py1 = Math.min(crop.side - 1, Math.ceil(sy1) - 1);
    for (let dx = 0; dx < outEdge; dx += 1) {
      const sx0 = dx * scale;
      const sx1 = (dx + 1) * scale;
      const px0 = Math.floor(sx0);
      const px1 = Math.min(crop.side - 1, Math.ceil(sx1) - 1);
      let sumR = 0;
      let sumG = 0;
      let sumB = 0;
      let sumA = 0;
      for (let py = py0; py <= py1; py += 1) {
        const wy = Math.min(py + 1, sy1) - Math.max(py, sy0);
        if (wy <= 0) continue;
        for (let px = px0; px <= px1; px += 1) {
          const wx = Math.min(px + 1, sx1) - Math.max(px, sx0);
          if (wx <= 0) continue;
          const weight = wx * wy;
          const [r, g, b, a] = sample(px, py);
          const alpha = a / 255;
          sumR += r * alpha * weight;
          sumG += g * alpha * weight;
          sumB += b * alpha * weight;
          sumA += a * weight;
        }
      }
      const offset = (dy * outEdge + dx) * 4;
      if (sumA <= 0.0001) {
        out[offset] = 0;
        out[offset + 1] = 0;
        out[offset + 2] = 0;
        out[offset + 3] = 0;
      } else {
        out[offset] = Math.round(Math.min(255, sumR / (sumA / 255)));
        out[offset + 1] = Math.round(Math.min(255, sumG / (sumA / 255)));
        out[offset + 2] = Math.round(Math.min(255, sumB / (sumA / 255)));
        out[offset + 3] = Math.round(Math.min(255, sumA / (scale * scale)));
      }
    }
  }
  return out;
}

const sheets = SHEETS.map((entry) => ({
  ...entry,
  sheet: convertWebp(join(sourceDir, entry.file)),
}));
for (const { sheet, file } of sheets) {
  if (sheet.width !== CELL_EDGE * 3 || sheet.height !== CELL_EDGE * 3) {
    throw new Error(
      `${file}: expected a 3x3 grid of ${CELL_EDGE}px cells, got ${sheet.width}x${sheet.height}`,
    );
  }
}

// One shared crop rectangle from the union of all alpha content across both sheets.
let union = { minX: CELL_EDGE, minY: CELL_EDGE, maxX: -1, maxY: -1 };
for (const { sheet } of sheets) {
  for (let row = 0; row < 3; row += 1) {
    for (let col = 0; col < 3; col += 1) {
      const bounds = cellAlphaBounds(sheet, col, row);
      union = {
        minX: Math.min(union.minX, bounds.minX),
        minY: Math.min(union.minY, bounds.minY),
        maxX: Math.max(union.maxX, bounds.maxX),
        maxY: Math.max(union.maxY, bounds.maxY),
      };
    }
  }
}
const contentW = union.maxX - union.minX + 1;
const contentH = union.maxY - union.minY + 1;
const side = Math.min(CELL_EDGE, Math.max(contentW, contentH) + PADDING * 2);
let x = Math.round((union.minX + union.maxX + 1) / 2 - side / 2);
let y = Math.round((union.minY + union.maxY + 1) / 2 - side / 2);
x = Math.max(0, Math.min(CELL_EDGE - side, x));
y = Math.max(0, Math.min(CELL_EDGE - side, y));
const crop = { x, y, side };
console.log(
  `shared crop in each ${CELL_EDGE}px cell: x=${crop.x} y=${crop.y} side=${crop.side} (content ${contentW}x${contentH}, union ${union.minX},${union.minY}..${union.maxX},${union.maxY})`,
);

mkdirSync(outputDir, { recursive: true });
for (const { names, sheet } of sheets) {
  for (let index = 0; index < names.length; index += 1) {
    const col = index % 3;
    const row = Math.floor(index / 3);
    const cell = sliceCell(sheet, col, row, crop, OUT_EDGE);
    const file = join(outputDir, `${names[index]}.png`);
    writeFileSync(file, encodePng(OUT_EDGE, OUT_EDGE, cell));
    console.log(`wrote ${names[index]}.png`);
  }
}
