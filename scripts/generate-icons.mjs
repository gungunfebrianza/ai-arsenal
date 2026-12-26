import fs from "node:fs";
import zlib from "node:zlib";
import path from "node:path";

const outDir = path.join("src-tauri", "icons");
fs.mkdirSync(outDir, { recursive: true });

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crcBuf]);
}

function encodePNG(width, height, rgba) {
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;
  const raw = Buffer.alloc(height * (1 + width * 4));
  for (let y = 0; y < height; y++) {
    raw[y * (1 + width * 4)] = 0;
    rgba.copy(raw, y * (1 + width * 4) + 1, y * width * 4, (y + 1) * width * 4);
  }
  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    sig,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", idat),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function renderIcon(size) {
  const buf = Buffer.alloc(size * size * 4);
  const cx = (size - 1) / 2;
  const cy = (size - 1) / 2;
  const maxR = size * 0.47;

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const dx = x - cx;
      const dy = y - cy;
      const dist = Math.hypot(dx, dy);
      const idx = (y * size + x) * 4;

      if (dist > maxR + 0.8) {
        buf[idx] = 0;
        buf[idx + 1] = 0;
        buf[idx + 2] = 0;
        buf[idx + 3] = 0;
        continue;
      }

      const edgeAlpha = Math.max(0, Math.min(1, maxR + 0.8 - dist));
      let r = 11;
      let g = 14;
      let b = 22;

      const ringOuter = size * 0.44;
      const ringInner = size * 0.31;
      if (dist >= ringInner && dist <= ringOuter) {
        const angle = (Math.atan2(dy, dx) + Math.PI * 2.5) % (Math.PI * 2);
        const t = angle / (Math.PI * 2);
        r = Math.round(16 + (6 - 16) * t);
        g = Math.round(185 + (182 - 185) * t);
        b = Math.round(129 + (212 - 129) * t);
      }

      const nx = dx / (size * 0.5);
      const ny = dy / (size * 0.5);
      const chevron =
        Math.abs(Math.abs(nx) * 1.45 + (ny + 0.12) - 0.34) < 0.095 &&
        ny > -0.34 &&
        ny < 0.3;
      const bar = Math.abs(ny - 0.14) < 0.065 && Math.abs(nx) < 0.24;
      if (chevron || bar) {
        r = 236;
        g = 253;
        b = 245;
      }

      buf[idx] = r;
      buf[idx + 1] = g;
      buf[idx + 2] = b;
      buf[idx + 3] = Math.round(255 * edgeAlpha);
    }
  }
  return buf;
}

function encodeICO(entries) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(entries.length, 4);
  const dir = Buffer.alloc(16 * entries.length);
  let offset = 6 + 16 * entries.length;
  entries.forEach((e, i) => {
    const pos = i * 16;
    dir[pos] = e.size >= 256 ? 0 : e.size;
    dir[pos + 1] = e.size >= 256 ? 0 : e.size;
    dir[pos + 2] = 0;
    dir[pos + 3] = 0;
    dir.writeUInt16LE(1, pos + 4);
    dir.writeUInt16LE(32, pos + 6);
    dir.writeUInt32LE(e.png.length, pos + 8);
    dir.writeUInt32LE(offset, pos + 12);
    offset += e.png.length;
  });
  return Buffer.concat([header, dir, ...entries.map((e) => e.png)]);
}

function encodeICNS(entries) {
  const chunks = entries.map(({ type, png }) => {
    const header = Buffer.alloc(8);
    header.write(type, 0, 4, "ascii");
    header.writeUInt32BE(8 + png.length, 4);
    return Buffer.concat([header, png]);
  });
  const totalLen = 8 + chunks.reduce((sum, c) => sum + c.length, 0);
  const fileHeader = Buffer.alloc(8);
  fileHeader.write("icns", 0, 4, "ascii");
  fileHeader.writeUInt32BE(totalLen, 4);
  return Buffer.concat([fileHeader, ...chunks]);
}

const png32 = encodePNG(32, 32, renderIcon(32));
const png64 = encodePNG(64, 64, renderIcon(64));
const png128 = encodePNG(128, 128, renderIcon(128));
const png256 = encodePNG(256, 256, renderIcon(256));
const png512 = encodePNG(512, 512, renderIcon(512));
const png1024 = encodePNG(1024, 1024, renderIcon(1024));

fs.writeFileSync(path.join(outDir, "32x32.png"), png32);
fs.writeFileSync(path.join(outDir, "128x128.png"), png128);
fs.writeFileSync(path.join(outDir, "128x128@2x.png"), png256);
fs.writeFileSync(path.join(outDir, "icon.png"), png512);
fs.writeFileSync(
  path.join(outDir, "icon.ico"),
  encodeICO([
    { size: 32, png: png32 },
    { size: 256, png: png256 },
  ]),
);
fs.writeFileSync(
  path.join(outDir, "icon.icns"),
  encodeICNS([
    { type: "icp4", png: png32 },
    { type: "ic11", png: png64 },
    { type: "ic07", png: png128 },
    { type: "ic12", png: png128 },
    { type: "ic08", png: png256 },
    { type: "ic13", png: png256 },
    { type: "ic09", png: png512 },
    { type: "ic14", png: png512 },
    { type: "ic10", png: png1024 },
  ]),
);
console.log("Generated icons (PNG, ICO, ICNS) in", outDir);
