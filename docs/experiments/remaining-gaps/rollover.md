# Reusing an evicted history row

Seven of the 15 throughput losses in the original comparison used the same
81-character plain line with CRLF. One additional loss used changing log lines
at 4096 bytes. Count these separately. Repeating the same line lets an engine
avoid work even when its general-purpose parser and editing costs stay flat.

## Profile

A Linux x86-64 release harness fed the existing 4 MiB plain or 60,000-line
changing workload 200 times to one 40×120 terminal with 2,000 history rows.
We sampled user-space cycles using `perf record -e cycles:u -c 451000`,
pinned to CPU 5 of a Ryzen 7 9700X. The table shows self samples by symbol.
Inlining affects attribution. This profile covers repeated feeds after
startup, unlike the fresh processes used to measure throughput.

| Workload | Grid::scroll_up | Grid::save_ascii | State::ingest_lines |
| --- | ---: | ---: | ---: |
| Plain 512 B | 23.2% | 26.3% | <3% |
| Plain 2048 B | 17.2% | 38.2% | 3.6% |
| Changing 4096 B | 36.4% | 4.1% | 19.5% |

Most of the work on repeated lines happens after the parser identifies
the bytes. Rotating a full history ring in `save_ascii` after constructing a
replacement patch had little effect. Matching identical rows there helped
modestly. Moving the comparison before converting cached bytes into UTF-8
let us bypass both patch construction and movement of live row buffers.

## Experiment

If a full-screen upward scroll would evict an unmodified, unstyled,
unwrapped patch matching the live row in both bytes and column count, reuse
the retained row by rotating history. Clear and rotate the outgoing live
row. Other cases take the existing archival path. Offsets and eviction
accounting remain in the common scroll code.

The [raw observations](pa-confirm.tsv) compare a clean 4501c6b build against
the isolated row-reuse patch (ecd5afd) with Rust 1.96.1 and the locked benchmark
workspace. Seven exploratory pairs preceded a second series of 13 alternating
pairs on CPU 5 with 23 workloads. Other work ran concurrently. The changes
below are medians of within-pair differences, which resist interference
better than ratios of the separate medians.

| Throughput | Paired change | Candidate faster |
| --- | ---: | ---: |
| Plain 128 B | +28.6% | 13/13 |
| Plain 192 B | +24.9% | 12/13 |
| Plain 256 B | +33.7% | 13/13 |
| Plain 384 B | +29.7% | 13/13 |
| Plain 512 B | +35.1% | 13/13 |
| Plain 1024 B | +34.6% | 13/13 |
| Plain 2048 B | +48.2% | 13/13 |
| Changing 4096 B | +1.7% | 10/13 |
| Changing 64 B | −0.9% | 2/13 |
| Mixed 64 B | −0.3% | 5/13 |
| CJK 64 B | +0.03% | 7/13 |
| CJK variable ≤31 B | −0.5% | 6/13 |
| Neovim variable ≤15 B | +4.0% | 13/13 |

Both memory workloads had equal median active PSS. All selected state
fields matched. The isolated patch passed 66 all-feature tests including
the doctest, strict Clippy, 81 recorded schedules and 25,000 generated
differential streams. The changing-lines workload still needs a different
approach. A future experiment could archive consecutive outgoing rows in
one pass and rotate the live ring once per batch. Measure editing, reflow,
readback, and memory with varying-width content before adopting that change.

## Reproduction

Set BASE and NEW to absolute paths to the unpatched and isolated patched
release binaries. From the standalone benchmark directory run

```sh
cases='^fixed (plain (128|192|256|384|512|1024|2048|4096)|changing-lines .*|mixed (16|64|4096)|cjk (64|4096)|bare 16)$|^variable (mixed 15|nvim 15|cjk 31)|^memory |^app-single (cargo|git)'
python3 slim.py "$NEW" --baseline "$BASE" --all --filter "$cases" --cpu 5 --rotations 13 > pa-confirm.tsv
```

Pair observations by case and rotation. Compute `100 * (candidate / baseline - 1)`
within each pair, then take the median across rotations. This series tests
one optimization in isolation. Use the complete four-engine suite on a
combined candidate before reporting competitive rankings.
