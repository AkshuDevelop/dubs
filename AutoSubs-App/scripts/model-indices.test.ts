import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const manifest = JSON.parse(
  fs.readFileSync(path.join(here, "..", "models.json"), "utf8"),
);

test("models.json uses unique string IDs with 38 TinyASR packs and 14 GGUF models", () => {
  const models: Array<{ id: string; engine: string; bundled?: boolean }> = manifest.models;
  const ids = models.map((m) => m.id);
  assert.equal(new Set(ids).size, ids.length, "model IDs must be unique");

  const tinyasr = models.filter((m) => m.engine === "tiny_asr");
  const gguf = models.filter((m) => m.engine === "transcribe_cpp");
  const whisper = models.filter((m) => m.engine === "whisper");

  assert.equal(tinyasr.length, 38, "expected 38 TinyASR language packs");
  assert.equal(gguf.length, 14, "expected 14 transcribe-cpp GGUF models");
  assert.equal(whisper.length, 0, "zero Whisper models permitted");

  const bundled = models.find((m) => m.id === "tinyasr:en-es-it-pt");
  assert.ok(bundled, "default bundled model tinyasr:en-es-it-pt must exist");
  assert.equal(bundled.bundled, true);
});
