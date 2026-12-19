// Exercise the same ES module and WebAssembly binary that the page loads.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import init, { Terminal } from "./pkg/lipan_vt_web.js";

const path = new URL("./pkg/lipan_vt_web_bg.wasm", import.meta.url);
await init({ module_or_path: await readFile(path) });

const vt = new Terminal(2, 16);
try {
  const encode = (s) => new TextEncoder().encode(s);
  for (const byte of encode("東京\r\ne\u0301\x1b[6")) {
    assert.equal(vt.feed(Uint8Array.of(byte)).length, 0);
  }
  assert.deepEqual(vt.feed(encode("n\x1b[5n")), encode("\x1b[2;2R\x1b[0n"));
  assert.equal(vt.screen(), "東京\ne\u0301");
  vt.resize(2, 4);
  assert.throws(() => vt.resize(2, 513), /columns/);
  vt.feed(encode("\x1bcabcdefghij"));
  assert.equal(vt.screen(), "efgh\nij");
  vt.feed(encode("\x1b[?2026h\x1b[HZ"));
  assert.equal(vt.screen(), "efgh\nij");
  vt.flushSync();
  assert.equal(vt.screen(), "Zfgh\nij");
} finally {
  vt.free();
}
