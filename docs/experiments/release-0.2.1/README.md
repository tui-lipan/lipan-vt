# lipan-vt 0.2.1 qualification

We tested [3c90370](https://github.com/tui-lipan/lipan-vt/commit/3c90370c25213dfdd8c3596d8ccfa509f7e23644)
on a [Ryzen 7 9700X](ryzen/REPORT.md) and a
[hosted EPYC 9V45](epyc/REPORT.md). The [hosted job](https://github.com/tui-lipan/lipan-vt/actions/runs/50812637629)
used Rust 1.100.1 on CPU 0. Local runs used Rust 1.96.1 on CPU 7.
The prior hosted run used an EPYC 7763. Compare engines within each run.

| Cases led by lipan-vt | Ryzen | EPYC |
| --- | ---: | ---: |
| Ingestion with matching viewport text and cursor | 67/67 | 66/67 |
| Subset with matching styled viewport | 51/51 | 50/51 |
| Changing history, total throughput | 15/15 | 15/15 |
| Changing history, rollover throughput | 15/15 | 15/15 |
| Changing history, smallest active PSS increase | 15/15 | 15/15 |
| Application replay, single and sustained | 12/12 | 12/12 |
| Amortized write latency | 5/5 | 3/5 |
| Observation, including adapter conversion | 9/9 | 8/9 |
| Resize, narrow and widen | 8/10 | 8/10 |

The [benchmark](../../../benches/standalone-vt/) uses medians. Thirteen
ingestion cases with engine exclusions fall outside the 67. The other
suites rank eligible implementations per case. Alacritty lacks DEC 2027
clustering. The [Ryzen](ryzen/verification.tsv) and [EPYC](epyc/verification.tsv)
verification tables both match the [earlier candidate](../fragmented-streams/verification.tsv)
byte for byte. They retain the known cross-engine differences in wrapping,
styles and history. The [independent auditor](https://github.com/tui-lipan/tui-benchmarks/blob/6238581017f86456003c22dc4670e987560cddf3/emulator/compare.py)
accepted both runs using its report function with the tested revision.
It checks ingestion states and order, rates and the common 49,000-line
history suffix. Each history driver also checks every retained line.

## Investigating the two losses

The [first candidate](../fragmented-streams/) lost 5.5% on legacy emoji
at 65,536 bytes and 4.8% on unique RGB at 64 bytes. Profiles identified
two costs. Repeated hard lines containing complex emoji could require
one scrollback eviction and insertion per copy. The engine now shares
a complete record and appends the retained copies in bulk. Rapid RGB
changes repeatedly searched a 16-entry palette. The full palette now
probes one slot, checks every color and reuses an allocation only when
uniquely owned. Batch-local RGB pens skip a redundant hash insertion.

These are [nine alternating pairs](engine-only.tsv) against 0.2.0
(876b28c) with the original adapter on both binaries. The columns give
[medians](engine-only-medians.tsv). All nine pairs improved on each row.

| Workload | Unit | 0.2.0 | 0.2.1 |
| --- | --- | ---: | ---: |
| Legacy emoji, 65,536 B | MiB/s | 2828.89 | 3925.15 |
| Unique RGB, 64 B | MiB/s | 455.54 | 559.79 |
| Unique RGB, 4096 B | MiB/s | 809.62 | 1010.16 |
| CJK, 64 B | MiB/s | 416.51 | 723.17 |
| ASCII, one byte | ns/write | 12.76 | 8.50 |
| Han, three bytes | ns/write | 15.76 | 12.45 |

Single writes reserve bounded row space and validate a complete Han
scalar before appending. Packed grapheme history can split or rejoin at
a clean column boundary without expanding cells. Wrapped packed heads
serialize as styled TLNH v1 records. In a separate [nine-pair resize run](resize-pairs.tsv)
with the original adapter, 10,000 emoji lines narrowed in 0.5923 vs
4.6121 ms and widened in 0.2512 vs 2.3269 ms. These ratios of medians
are 7.8× and 9.3×. An exploratory three-pair widening result of 11.7×
was higher. The full-history styled case intentionally evicts lines on
narrowing. The expected retained suffix matched.

## Observation and tradeoffs

The [adapter change](https://github.com/tui-lipan/lipan-vt/commit/626a10d)
uses the renderer's ASCII run contract, writing every cell and reusing
the first mapped style only when valid. A test compares scalar and run
conversion for every subrange of a row containing marks, links, wide
characters and style changes. With identical engine sources, the
[adapter pairs](adapter-final.tsv) reduced median full viewport conversion
from 12.77 to 4.98 µs and full repaint from 14.21 to 5.29 µs.
Cursor-only damage rose from 54.38 to 55.92 ns. These are adapter results.
The original adapter measured 12.96 vs 12.82 µs for full reads across
engine versions. Neither measurement includes PTY or display time.

* With the original adapter, clustered emoji writes slowed from 64.67
  to 69.37 ns and clustered emoji at 64 B fell from 159.97 to 153.08
  MiB/s. Mixed ANSI at 16 B fell from 383.68 to 366.20 MiB/s.
* The [complete release binary pairs](paired.tsv) and [medians](medians.tsv)
  show a single Neovim replay rising from 21.86 to 23.95 µs. With the
  original adapter it fell from 21.87 to 21.33 µs. Ingestion timings
  are sensitive to the linked binary even outside viewport conversion.
* On EPYC, Rio led the fixed 4096-byte single Neovim input at 187.50 vs
  171.03 MiB/s and cursor-only updates at 62.6 vs 71.0 ns. Alacritty
  led ASCII at 11.6 vs 13.8 ns and Han at 16.2 vs 17.6 ns. Ryzen Han
  was close at 12.7 vs 12.8 ns. Amortized leads do not imply p99 leads.
* Rio led styled widening for both 10k and 50k rows on both machines.
  Ghostty used less memory after explicit idle compression. Lipan-vt
  led active styled 50k rollover at 4.56 vs 5.74 ms on Ryzen and
  5.78 vs 7.25 ms on EPYC.

## Reproduction

Run the [same commands](../fragmented-streams/#reproduction) at 3c90370
for the four-engine and paired trials. For the original adapter, restore
only the bench-lipan main.rs from d181e79 in a scratch checkout before
building. For the adapter comparison, use this executable as the baseline
and filter slim.py with `observe (viewport-full|damage-)`. The additional
resize pairs record both time fields from each resize invocation and
check the remaining state fields for equality.

[CI](https://github.com/tui-lipan/lipan-vt/actions/runs/50812637518)
passed on Linux, macOS and Windows. Local [qualification](../../../qualification/)
passed 81 corpus schedules, 25,000 generated streams and 100,000 fuzz
runs with seed 849 and a 2048-byte bound. Both [Rozi clients](../../rozi.md)
passed the isolated Linux integration check.
