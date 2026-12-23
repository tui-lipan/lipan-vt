# Parser qualification

Run from the project root on Linux or macOS with Git, Bash, tar, sed, patch and Rust.

```sh
./qualification/run.sh 2000
```

The script fetches the pinned tui-lipan commit
`9ebf3c3d336835adc4c13b026de904a9fc45effe` and extracts its engine and corpus
under `qualification/target`. Set `TUI_LIPAN` to an absolute path to a local
checkout containing that commit to skip fetching. The reference changes in
two ways: its Cargo name, and [height-resize.patch](height-resize.patch). Neither
the old engine nor its parser enters the main crate's dependency graph.

The patch declares an intended difference. The pinned engine drops text below
the cursor when the primary screen gets shorter, and the candidate
[keeps it](../docs/architecture.md#height-changes). The patch implements that rule
separately in the reference, so resizes stay in the comparison. When it was added, 1 of
81 corpus schedules and 134 of 2,000 generated streams diverged without it. Because the
expected result now comes from this project, the [height tests](../tests/height_resize.rs)
and not this comparison are the evidence for the rule itself.

Each of the 27 recorded or handwritten streams is fed to both versions in
batches, one byte at a time and with seeded 1–31 byte splits. Both engines get
the same random resizes. This stresses reflow and parser recovery at small
dimensions. It does not replay the original capture geometry or compare to
the framework's Alacritty goldens. Additional generated streams mix UTF-8,
malformed bytes, styles, keyboard modes, alternate screens, queries, DCS,
OSC, synchronized updates and graphics escapes. The count argument selects
seeds starting at zero. For seed 42, run with 43 to stop after that case.

Four checkpoints per run compare text, cell styles and links, wrapping,
cursor, screen, title, history, bells, replies, synchronization, clipboard
events and damage. An isolated negative control that inserted an extra
character after a single-byte `a` failed at `alt_screen.vt`, seed 1, step 0.

## Fragmentation fuzzing

Install `cargo-fuzz` and nightly Rust. The corpus setup uses files extracted
by the preceding command. It is optional.

```sh
mkdir -p fuzz/corpus/stream
cp qualification/target/tests/fixtures/terminal-corpus/*.vt fuzz/corpus/stream/
cargo +nightly fuzz run stream -- -seed=849 -runs=50000 -max_len=2048
```

The fuzzer compares whole and bytewise feeds of the candidate, including
a sync timeout and resizes down to one column and back. Save any failing
artifact and replay it with `cargo +nightly fuzz run stream <artifact>`.
Corpus evolution and coverage depend on the toolchain and the starting
files. A finite run cannot establish correctness for all inputs.

The regular test suite separately exercises versioned history restoration
and oversized OSC rejection. Hosts remain responsible for rendering images
and saving the rest of a session.
