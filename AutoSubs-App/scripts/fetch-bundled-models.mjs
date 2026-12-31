#!/usr/bin/env node

// Idempotent, SHA-256-verified fetcher for DUBS bundled offline TinyASR models.
// Downloads into src-tauri/resources/bundled-models/ (gitignored).
// Run automatically by `npm run build:tauri-prep`.

import crypto from 'crypto';
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const OUT_DIR = path.join(__dirname, '..', 'src-tauri', 'resources', 'bundled-models');
const BASE_URL = 'https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models';

// Manifest of bundled offline files. `sha256` can be null on first pin if upstream
// hasn't published a digest; we print the verified digest after download so it
// can be pinned for reproducible CI builds.
const BUNDLED_FILES = [
  {
    name: 'en-es-it-pt.tzf.gz',
    url: `${BASE_URL}/en-es-it-pt.tzf.gz`,
    sha256: '7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20',
  },
  {
    name: 'tinylid.bin.gz',
    url: `${BASE_URL}/tinylid.bin.gz`,
    sha256: '40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876',
  },
  {
    name: 'silero_vad.onnx.gz',
    url: `${BASE_URL}/silero_vad.onnx.gz`,
    sha256: '4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13',
  },
];

function computeSha256(filePath) {
  return new Promise((resolve, reject) => {
    const hash = crypto.createHash('sha256');
    const stream = fs.createReadStream(filePath);
    stream.on('data', (chunk) => hash.update(chunk));
    stream.on('end', () => resolve(hash.digest('hex')));
    stream.on('error', reject);
  });
}

async function downloadFile(url, destPath) {
  const tmpPath = `${destPath}.part`;
  const resp = await fetch(url, { redirect: 'follow' });
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status} downloading ${url}`);
  }
  const buffer = Buffer.from(await resp.arrayBuffer());
  fs.writeFileSync(tmpPath, buffer);
  fs.renameSync(tmpPath, destPath);
  return buffer.length;
}

async function main() {
  fs.mkdirSync(OUT_DIR, { recursive: true });
  let downloaded = 0;

  for (const item of BUNDLED_FILES) {
    const dest = path.join(OUT_DIR, item.name);
    if (fs.existsSync(dest) && fs.statSync(dest).size > 0) {
      const digest = await computeSha256(dest);
      if (!item.sha256 || digest === item.sha256) {
        const sizeMb = (fs.statSync(dest).size / (1024 * 1024)).toFixed(2);
        console.log(`[bundled-models] OK (cached) ${item.name} (${sizeMb} MiB) sha256=${digest}`);
        continue;
      }
      console.warn(`[bundled-models] SHA mismatch for ${item.name}, re-downloading...`);
      fs.unlinkSync(dest);
    }

    console.log(`[bundled-models] Downloading ${item.name} from ${item.url}...`);
    const bytes = await downloadFile(item.url, dest);
    const digest = await computeSha256(dest);
    if (item.sha256 && digest !== item.sha256) {
      fs.unlinkSync(dest);
      throw new Error(`SHA-256 mismatch for ${item.name}: expected ${item.sha256}, got ${digest}`);
    }
    const sizeMb = (bytes / (1024 * 1024)).toFixed(2);
    console.log(`[bundled-models] Saved ${item.name} (${sizeMb} MiB) sha256=${digest}`);
    downloaded++;
  }

  console.log(`[bundled-models] Done (${downloaded} downloaded) -> ${path.relative(process.cwd(), OUT_DIR)}`);
}

main().catch((err) => {
  console.error('[bundled-models] Failed:', err.message);
  process.exit(1);
});
