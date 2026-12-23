# Engine boundaries

The behavior and performance reference is [tui-lipan 9ebf3c3](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe/crates/lipan-vt).
With Rust 1.96.1 on Linux the standalone all-feature suite passed 60 tests and one
doctest. Reproduce in that checkout with `cargo test -p lipan-vt --all-features`.
The original four-engine runner is in `benches/standalone-vt` at that revision.

* Applications own a single-threaded `Terminal`. Feed arbitrary byte fragments,
  consume replies in order, and borrow rows until the next mutation. Hosts own
  I/O, rendering, input, clipboard policy, sync deadlines and image decoding.
* Framework integrations use `integration::NativeEngine` for direct access
  to the grid, damage, cursor anchors and replay. Feed each fragment once
  and handle replies and grid changes through `integration::EngineObserver`.
  Borrow rows until the next mutation.
* Parsing and grid editing share one ordered dispatch stream. The fast paths
  must preserve cursor and reply ordering, grapheme continuation across reads
  and synchronized frame boundaries.
* The historical reference uses vte 0.15 and optionally exposes Alacritty
  0.26 cells. Those dependencies stay in the reference build. The current
  core uses memchr for scans, smallvec and rustc-hash for compact storage
  and lookup, unicode-width and unicode-segmentation for display semantics,
  base64 for payloads and optional serde for host state.

## Qualification

Compare identical fragment schedules and inspect final cells, cursor, history,
damage and replies. The [historical reports](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe/docs/terminal)
distinguish live output from restore fidelity, visible markers from complete
scrollback, and engine throughput from loaded PTY latency. Keep these endpoints
separate. Record compiler, machine, rotations and exclusions with measurements.

## Current implementation

The core has no emulator or VT parser dependencies. A private streaming
decoder keeps the exact state for ESC, CSI, DCS, OSC, discarded strings and
UTF-8 recovery. It shares parameters with SGR. The run scanner can resume
immediately after a final byte. When the host needs an anchor, the decoder
flushes pending grid changes and calls `EngineObserver::anchor` at that
position in the stream. See the [0.2 migration guide](../README.md#upgrading-from-02)
for the changes to host callbacks and replay.

### Height changes

A resize that is both shorter and wider sets the width first, so that wrapped
rows are joined before the height decides which rows fit.

A shorter primary screen keeps text below the cursor. Inline programs such as
fzf rest the cursor above their list and redraw with relative moves. If the
terminal drops the list, the move down stops at the last row and the move
back up overwrites earlier output. `Grid::resize` therefore scrolls rows into
history while the cursor row stays on screen. Rows without text are dropped
first, even if colored, because `CSI J` fills the screen below a prompt with them.
kitty, Ghostty, foot and WezTerm also keep this text. xterm, VTE, Alacritty and
tmux drop it. The saved cursor moves with its text because inline menus
redraw from DECRC. It forgets rows that have left history.

This has a cost. A program whose first line scrolls into history can no longer
reach it. A multi-line prompt with the cursor in the middle then leaves a
copy of that line when it redraws, if the screen is shorter than the prompt.
Hosts avoid this by passing a `PromptAnchor`. Full-screen programs on the
primary screen can leave parts of old frames in history.

The [height tests](../tests/height_resize.rs) cover both screens.

The pinned reference drops the text. [Qualification](../qualification/) applies
this rule to it as a declared patch and compares everything else unchanged.

### Optional capabilities

* The [browser example](../web/) runs the same crate with a separate binding
  package. It demonstrates byte input, ordered replies and a resizable text grid.
* The existing history snapshot uses TLNH or TLVH with a bounded decoder.
  `NativeEngine::write_history_snapshot` returns false if the host must use
  replay. Decode with `DecodedHistorySnapshot::decode` and prepend in bounded
  steps to an engine of matching width. This is incremental restoration of one
  history snapshot. Sending deltas between snapshots would require a baseline
  identity and explicit handling of evictions and reflow.
* Keyboard and mouse encoders still live in tui-lipan. Moving them requires
  a portable event model covering Kitty flags, layout alternatives, modifiers,
  repeat and release, plus cell and pixel mouse coordinates. Validate against
  the framework's existing protocol cases before exporting a second API.
* A C interface would require a separate binding crate with ownership,
  threading, panic and row-lifetime contracts. The safe Rust core exposes no
  C ABI. Stabilizing a borrowed cell layout before measuring FFI consumers
  would constrain future grid changes.
