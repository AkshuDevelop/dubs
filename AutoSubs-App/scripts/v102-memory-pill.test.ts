import assert from "node:assert/strict";
import test from "node:test";
import {
  formatBytes,
  formatIdleTimeoutLabel,
  formatLoadedModelSummary,
  formatMemoryPillLabel,
} from "../src/components/shared/memory-pill-format.ts";

const MB = 1024 * 1024;

test("formatBytes handles zero, MB, and GB values", () => {
  assert.equal(formatBytes(0), "0 MB");
  assert.equal(formatBytes(-100), "0 MB");
  assert.equal(formatBytes(199 * MB), "199 MB");
  assert.equal(formatBytes(1536 * MB), "1.5 GB");
});

test("formatMemoryPillLabel formats idle state", () => {
  const result = formatMemoryPillLabel({
    processRssBytes: 199 * MB,
    loadedModelId: null,
  });
  assert.deepEqual(result, {
    ramLabel: "RAM: 199 MB",
    statusLabel: "Idle",
    isLoaded: false,
  });
});

test("formatMemoryPillLabel formats short active model names", () => {
  assert.deepEqual(
    formatMemoryPillLabel({
      processRssBytes: 420 * MB,
      loadedModelId: "tiny-asr-en",
    }),
    {
      ramLabel: "RAM: 420 MB",
      statusLabel: "TinyASR",
      isLoaded: true,
    },
  );

  assert.deepEqual(
    formatMemoryPillLabel({
      processRssBytes: 1024 * MB,
      loadedModelId: "nvidia/parakeet-tdt-0.6b-v2",
    }),
    {
      ramLabel: "RAM: 1.0 GB",
      statusLabel: "Parakeet",
      isLoaded: true,
    },
  );
});

test("formatLoadedModelSummary handles unloaded and loaded states", () => {
  assert.equal(
    formatLoadedModelSummary({
      loadedModelId: null,
      loadedModelBytesEstimate: 0,
    }),
    "None — unloaded to save RAM",
  );

  assert.equal(
    formatLoadedModelSummary({
      loadedModelId: "parakeet-tdt",
      loadedModelBytesEstimate: 640 * MB,
    }),
    "Parakeet (~640 MB)",
  );

  assert.equal(
    formatLoadedModelSummary({
      loadedModelId: "custom-model",
      loadedModelBytesEstimate: 0,
    }),
    "custom-model",
  );
});

test("formatIdleTimeoutLabel formats all timeout options", () => {
  assert.equal(formatIdleTimeoutLabel("immediate"), "Immediately after job");
  assert.equal(formatIdleTimeoutLabel("2m"), "2 min");
  assert.equal(formatIdleTimeoutLabel("5m"), "5 min");
  assert.equal(formatIdleTimeoutLabel("never"), "Never");
});
