# lipan-vt

lipan-vt is a headless, single-threaded emulator written in safe Rust. Applications use
`Terminal`. tui-lipan uses `integration::NativeEngine` and `EngineObserver`.
Both use the same ordered dispatch path. Keep PTYs, rendering, input encoding,
clipboard policy and synchronized-update deadlines in the host.

Before editing a file, read every `AGENTS.md` on its path from the repository root.
These are project defaults. Flag a conflict with the task and ask before departing from them.

## Preserve the engine boundary

- Keep one parser and grid implementation. Other emulators belong in the isolated
  benchmark workspace. [CI](.github/workflows/ci.yml) checks the library dependency tree.
- Feed each fragment once. A read can end inside UTF-8, a control string or a
  grapheme. Preserve reply order and the cursor position at each observer callback.
- Treat row indices and cursor coordinates separately. Row zero is the oldest
  retained row. The first live row is `history_size()`. `Terminal::cursor()` is
  relative to the live screen. `CursorAnchor::absolute_line` includes history.
  See the [API guide](README.md) and [architecture](docs/architecture.md).

## Verify the affected paths

Run from the repository root with Rust 1.96 or later. For a focused check use
`cargo test --locked --test streams fragments_retain_graphemes_links_styles_and_replies`.
Use the [contributor checks](CONTRIBUTING.md) for code changes. They cover both
default and all-feature builds. The benchmark, fuzz, qualification and web packages
have separate manifests and lockfiles.

| When changing | Check |
| --- | --- |
| Parsing, fast paths or replies | Compare whole and fragmented input in [streams](tests/streams.rs). Use `feed_with` to capture replies. `feed` discards them. |
| Unicode or resize | Exercise the [occupied margin](tests/wide_margin.rs), [width recovery](tests/width_recovery.rs), [joined emoji](tests/emoji_margin.rs) and [fragmented Han text](tests/han_fragments.rs) as applicable. For height changes check [retained rows and both cursors](tests/height_resize.rs). Check wraps and spacer cells as well as text. |
| History, reflow or snapshots | Check [rollover](tests/rollover.rs) and [restoration](tests/restoration.rs) for retained order, styles and links. |
| Parser or grid behavior | Run `./qualification/run.sh 2000` against the pinned reference. See [qualification](qualification/README.md) for a local reference checkout and fragmentation fuzzing. Reduce discrepancies to public regression tests. |
| Host callbacks or replay | Check the [observer contract](src/integration.rs) and the affected tui-lipan consumer. For Rozi, use the [historical isolation example](docs/rozi.md#reproduce) with current revisions. Verify both CLI and desktop lockfiles resolve the candidate. |
| Browser bindings | Follow the [WebAssembly and Node checks](web/README.md). |
| Performance measurements or benchmark code | Read the [benchmark instructions](benches/standalone-vt/AGENTS.md) before running trials. |

## Finish

- Use Conventional Commits and `git commit -s`. Document breaking changes and migration
  in [README.md](README.md), which also supplies the crate documentation.
- A version tag can publish to crates.io. Follow the [release procedure](CONTRIBUTING.md#releases)
  only for an authorized release. Use `cargo publish --locked --dry-run` for a preview.
- Update affected agent instructions, skills and references in the same commit.
  Report which paths applied, what the checks demonstrated and what remains unverified.
