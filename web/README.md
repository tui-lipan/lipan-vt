# Browser terminal example

Run the Rust emulator in a browser and inspect the resulting text and
device replies. This unpublished package keeps wasm-bindgen out of the
core crate. It needs Rust 1.96+, Node 22.13+ for the check and Python 3
for the local HTTP server.

From `web/`, with the `wasm32-unknown-unknown` target installed
(`rustup target add wasm32-unknown-unknown` if needed), run these commands.

```sh
cargo install --locked --root ./target/tools wasm-bindgen-cli --version 0.2.130 --bin wasm-bindgen
cargo build --locked --release --target wasm32-unknown-unknown
./target/tools/bin/wasm-bindgen --target web --out-dir pkg \
  target/wasm32-unknown-unknown/release/lipan_vt_web.wasm
node check.mjs
python3 -m http.server 8000 --bind 127.0.0.1
```

Open [the demo](http://127.0.0.1:8000/). The first message overwrites
a progress line and queries the cursor. Expect `Build complete ✓` and
`ESC [1;17R`. Send more lines and drag the width slider to reflow them.

## Using the module

```js
import init, { Terminal } from "./pkg/lipan_vt_web.js";
await init();
const vt = new Terminal(24, 80);
try {
  const reply = vt.feed(new TextEncoder().encode("東京\x1b[6n"));
  console.log(new TextDecoder().decode(reply));
  vt.resize(24, 40);
  document.querySelector("pre").textContent = vt.screen();
} finally {
  vt.free();
}
```

Pass raw `Uint8Array` chunks to `feed`, including splits inside UTF-8 or
escape sequences. Send the returned bytes back to the program in order.
A host can call `flushSync()` after a synchronized update deadline and
forward its replies too. Use bounded chunks to limit temporary JS and
WebAssembly copies.

This host exports plain text for the live grid with zero scrollback. It
accepts 1–256 rows and 1–512 columns. The page uses `textContent`, so
terminal text stays inert. It has no shell, network transport, clipboard
access, or style renderer. The Node check loads the same generated WebAssembly
as the browser and verifies fragmented input, replies, resizing, scrolling
and forced synchronization.
