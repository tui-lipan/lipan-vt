# lipan-vt

A headless Rust terminal emulator. Feed it PTY output or recorded bytes and
read the resulting screen, styled cells, cursor and scrollback. It needs no
terminal window, renderer or PTY library. The parser and grid are safe Rust
and use no external terminal emulator or VT parser.

## Getting started

Use Rust 1.96 or later. Add the crate to your Cargo manifest.

```toml
[dependencies]
lipan-vt = "0.4.1"
```

A single terminal retains incomplete sequences between calls.

```rust
use lipan_vt::{CellAttrs, Terminal};

let mut vt = Terminal::new(2, 40, 1000);
vt.feed(b"building\r\n\x1b[1;32mdone\x1b[m");
assert_eq!(vt.text(), "building\ndone");
let row = vt.row(1).unwrap();
assert!(row.cells()[0].attributes().contains(CellAttrs::BOLD));

let mut replies = Vec::new();
vt.feed_with(b"\x1b[6n", |bytes| replies.extend_from_slice(bytes));
assert_eq!(replies, b"\x1b[2;5R");
```

Rows and columns are zero-based. Row zero is the oldest retained row.
Use `history_size()` for the first live row. `text()` separates physical
rows with newlines, including soft wraps and trailing empty rows.
`row()` exposes the wrap bit and all columns, including wide spacers.
`set_grapheme_clustering(true)` enables DEC mode 2027 by default.

Without mode 2027, each scalar advances the cursor by its own width. For the
text below that matches glibc's `wcwidth`. With the mode on, a grapheme
cluster takes one or two columns. `text()` returns the original scalars
in both cases.

| Text | Columns, 2027 off | Columns, 2027 on |
| --- | ---: | ---: |
| Family joined from three people `👩‍👩‍👧` | 6 | 2 |
| Flag `🇵🇱` | 2 | 2 |
| One regional indicator `🇵` | 1 | 2 |
| Heart with VS16 `❤️` | 1 | 2 |

With autowrap on, a two-column glyph that does not fit starts the next row.

`resize()` rewraps the primary screen and its history to the new width. When
the primary screen gets shorter, rows without text below the last text go first.
Rows then move from the top into history until the text fits or the cursor
reaches the top row. Text that still does not fit below the cursor is dropped.
If the screen also gets wider, wrapped rows are joined before any are dropped.
Growing the screen brings rows back from history. On a height change the
saved cursor (DECSC) moves with its text. The alternate screen has no history, so it is cropped
from the bottom up to the cursor row, then from the top.

Use `feed_with` for interactive programs and queue replies back to the
child process. `feed` discards replies. Handle any pending OSC 52 writes
with `drain_clipboard_events` after each batch. The queue retains the first
1,024 requests up to 4 MiB of decoded text. It drops a write that exceeds
either limit and ignores subsequent writes until drained. The library never
touches the host clipboard.
Hosts choose a deadline for synchronized updates and call `flush_sync` if
the application leaves one open. Keyboard encoding, shell integration,
image rendering and session transport belong to the host.

The default build has no optional features. `serde` enables serialization
of the modifyOtherKeys mode. `image-placeholders` reserves Kitty's image
placeholder for a graphics-aware host.

## Host integration

Use `Terminal` for direct emulation. Hosts that need shell integration or
ordered grid notifications can feed bytes to [`integration::NativeEngine`]
with an [`integration::EngineObserver`]. The parser dispatches events in
stream order, including across reads that split an escape sequence.

### Upgrading from 0.4

This affects hosts that pass `track` to a resize. `ResizeOutcome::relocated` now
holds `(i64, u16)` for each point, and both numbers can be outside the grid:

- A negative line fell off the top: -1 was right above the oldest retained line.
  0.4 reported `None`. Use it to keep the lower rows of something taller than one
  row, or treat it as gone. `None` now means that the row went off the bottom, or
  that the point is on the alternate screen.
- A column at or above the number of columns belongs to a point beside the text
  that has no cell left on its line. Leave what you draw there off screen, and
  pass the column back unchanged at the next resize. The point returns to its
  place once the screen is wide enough. 0.4 moved such a point to the last
  column, where it could end up on the text.
- Coming from 0.4.0, tracked points also no longer change the text a resize
  keeps. A point on a blank row at the bottom is `None` if the rewrap needs that
  row for text.

### Upgrading from 0.3

The API is unchanged, but a resize keeps more text on the primary screen:

- A shorter screen moves rows from the top into history to keep text below the
  cursor. 0.3 dropped that text. Only rows above the cursor can move, so a
  cursor near the top can still cost the last rows.
- A screen that gets shorter and wider at once keeps wrapped text that fits at
  the new width.
- The DECSC position follows its row into and out of history.

After such a resize `history_size()` can be larger and the cursor row smaller
than before. Read both again after every resize. A program that redraws the
primary screen without marking its prompt can leave more old rows in history.

### Upgrading from 0.2

The `Terminal` API is unchanged. For low-level integrations:

- Remove the `TerminalEngine` import and replace generic engine parameters
  with `NativeEngine`. Its methods are now inherent. Use `Row<'_>` for rows
  and `std::rc::Rc<str>` for link handles.
- Replace `semantic::SemanticParser`, `scan_ahead` and `EngineStop` handling
  with a single call to `NativeEngine::feed` per chunk. Drop `wants_anchor`
  and return `None` from `take_anchor` when no action is pending. Receive
  mouse mode replies through `respond` along with all other replies, and
  remove `ordered_reply`.
- Remove `compress_idle` calls. The grid compacts rows as they enter history.
- Pass `&NativeEngine` to `replay::write_grid_repaint` and
  `replay::write_cursor` and let Rust infer the writer type. Use
  `replay_state()` and `replay_grapheme_modes()` directly without unwrapping.
  Tab stops are borrowed. `write_keyboard_stack` now returns `io::Result<()>`.

For local API documentation, run `cargo doc --all-features --no-deps --open`.

## Standalone benchmarks

The [four-engine benchmark](https://github.com/tui-lipan/lipan-vt/tree/main/benches/standalone-vt)
runs lipan-vt, alacritty_terminal, libghostty-vt and rio-vt in separate release
executables. It measures the engine directly, without PTY transport or rendering.

Read the [0.2.0 measurements](https://github.com/tui-lipan/lipan-vt/tree/main/docs/experiments/development-workloads)
for paired throughput, latency, memory and cases where another engine leads.
The [experiment log](https://github.com/tui-lipan/lipan-vt/tree/main/docs/experiments)
covers previous builds, regressions and rejected optimizations.

## Try it locally

Use Rust 1.96 or later. From a checkout run the examples below.

```sh
cargo run --example inspect
printf 'first\r\nsecond' | cargo run --quiet --example replay
```

The [inspection example](https://github.com/tui-lipan/lipan-vt/blob/main/examples/inspect.rs)
shows how to skip wide spacers. The replay example accepts binary stdin and
prints the retained rows. An interactive host should service replies during
each read and set a deadline for synchronized output.

## Resources

The parser limits OSC to 4 MiB, drops oversized commands through their
terminator and bounds CSI/DCS headers to 32 numeric slots and two markers.
Synchronized output commits at 2 MiB. Choose geometry and scrollback limits
for your memory budget. Links and styles have variable size.

- [Browser example and WebAssembly bindings](https://github.com/tui-lipan/lipan-vt/tree/main/web)
- [Architecture and baseline](https://github.com/tui-lipan/lipan-vt/blob/main/docs/architecture.md)
- [Differential tests and fuzzing](https://github.com/tui-lipan/lipan-vt/tree/main/qualification)
- [Contributing and releases](https://github.com/tui-lipan/lipan-vt/blob/main/CONTRIBUTING.md)
- [MPL-2.0](https://github.com/tui-lipan/lipan-vt/blob/main/LICENSE) and [attribution](https://github.com/tui-lipan/lipan-vt/blob/main/NOTICE.md)
