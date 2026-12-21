# Fragmented input and scrollback after 0.2.0

On the Ryzen 7 9700X, lipan-vt led **67 of 67 comparable ingestion cases**
and **15 of 15 changing-history cases** for both total and rollover throughput.
It had the smallest active PSS increase in each history case. The [0.2.0
Ryzen measurements](../development-workloads/) led 62, 13 and 12 respectively.
These are local engine results. They exclude PTY transport and rendering.
The hosted EPYC comparison has not been repeated.

## Four-engine results

The [complete tables](REPORT.md) use the existing eligibility rules and
median MiB/s on CPU 7. These are the five previous ingestion gaps. A ≤ sign
denotes seeded fragmentation. Ghostty was the closest competitor in each.

| Input | Read bytes | lipan-vt | Ghostty |
| --- | ---: | ---: | ---: |
| Changing lines | 4096 | 2612.80 | 2135.89 |
| CJK | 64 | 641.91 | 511.70 |
| CJK | ≤15 | 237.54 | 201.03 |
| CJK | ≤31 | 342.90 | 289.89 |
| CJK | ≤63 | 406.65 | 358.55 |

The smallest lead was 0.95% on one Neovim replay at 4096 bytes
(257.00 vs Rio's 254.59 MiB/s). Small margins can reverse with scheduling
and executable layout. Across the [fixed](fixed-summary.tsv) and
[variable](variable-summary.tsv) tables, 13 more cases have at least one
engine excluded. Ghostty led two of those, clustered emoji at ≤15 and ≤31 B.

All 67 matched viewport text and cursor. The 51 with matching styled
viewports also all favored lipan-vt. Differences in blank-cell styles,
wrapping and history retention between engines remain. The
[verification file](verification.tsv) matched the previous run byte for
byte. The [external auditor](https://github.com/tui-lipan/tui-benchmarks/blob/6238581017f86456003c22dc4670e987560cddf3/emulator/compare.py)
accepted the non-timing ingestion fields, rates, input sizes and common
49,000-line history digests. The driver checked every retained history line.

## Paired measurements

We alternated the working tree and unchanged lipan-vt 876b28c for nine
pairs per case in a separate run. Rates are medians in MiB/s. Speedup is
the median of the nine within-pair ratios. Each row below improved in all
nine pairs. See the [113-case data](paired.tsv), [medians](medians.tsv) and
[changing-history trials](paired-history/history-raw.tsv).

| Workload | Read bytes | Before | After | Speedup |
| --- | ---: | ---: | ---: | ---: |
| Changing lines | 4096 | 2098.07 | 2578.12 | 1.24× |
| CJK | 64 | 419.13 | 643.98 | 1.54× |
| CJK | ≤15 | 147.32 | 239.70 | 1.63× |
| CJK | ≤31 | 215.14 | 344.01 | 1.60× |
| CJK | ≤63 | 264.00 | 406.29 | 1.54× |
| Markdown, total | 64 | 187.40 | 464.13 | 2.48× |
| Markdown, rollover | 64 | 198.13 | 530.06 | 2.67× |
| Markdown, rollover | ≤63 | 156.46 | 323.95 | 2.07× |
| Markdown, rollover | 4096 | 526.91 | 743.73 | 1.41× |

The largest paired gain was 2.67×. At 64 B the Markdown stream used
6.70 MiB of active PSS above baseline, down from 7.97 MiB. Rollover
measures the last 100,000 of 150,000 rows. Ratios above 10× between
different engines on repetitive whole-buffer inputs predate this change.

### What changed

* Short Han runs validate UTF-8 while writing the glyph and spacer. A
  split scalar stays in the parser. A failed append rolls back before the
  normal decoder handles malformed input, marks or wrapping.
* A few wide characters in otherwise narrow prose used to expand a full
  live row into cells. The grid now copies spans of UTF-8 between wide
  spacers. Cursor checks at the end of the row can use this compact form.
* When scrollback fills, the grid can overwrite a batch of evicted slots
  in order and rotate both rings once. Printable ASCII scanning also finds
  line boundaries. Styled batches reuse the existing truecolor parser.
* Single writes, synchronized output fragments, named foreground changes
  and bracketed paste toggles take shorter paths through dispatch.

### Tradeoffs

The largest paired throughput loss was 5.5% for legacy emoji at 65536 B.
Unique truecolor at 64 and 4096 B lost 4.8% and 4.4%, respectively, in
nine of nine pairs. Whole-buffer Latin lost 4.0% and single Neovim at
4096 B lost 3.8%. Other reductions included plain 65536 B and mixed 1024 B.
All state checks in the paired runner matched.

The separate [application replays](apps-summary.tsv) favored lipan-vt on all
six recordings, both single and sustained. Other tests still have gaps.
Alacritty led [one-byte ASCII and three-byte Han latency](latency-summary.tsv)
and four [observation](observe-summary.tsv) cases. Rio led styled widening
and emoji [resize](resize-summary.tsv). Ghostty led [styled 50k
rollover](memory-rollover-summary.tsv) at 5.75 vs 6.07 ms and used less
memory after idle compression.

## Reproduction

The [environment](environment.json) and [history environment](history-environment.json)
record the checked-out base revision. The benchmark used the uncommitted
engine changes accompanying this report, with the original harness and
lockfile. The candidate source fingerprint from
`git ls-files -z src | xargs -0 sha256sum | sha256sum` was
`edc10c16f9a0df9073593913de9cacc2d32ae4ffbdb57ca6d16e09deeea1f126`.
Use Rust 1.96.1 and Zig 0.17.1. Set BASE to the absolute path of
bench-lipan built at 876b28c in a separate target directory.

```sh
export CARGO_TARGET_DIR="$PWD/target"
suite=benches/standalone-vt
out=$(mktemp -d)
cargo build --locked --release --manifest-path "$suite/Cargo.toml"
python3 "$suite/run.py" --cpu 7 --out-dir "$out"
python3 "$suite/history.py" --cpu 7 --rotations 5 --out-dir "$out"
python3 "$suite/slim.py" target/release/bench-lipan --baseline "$BASE" \
    --cpu 7 --rotations 9 --all >"$out/paired.tsv" 2>"$out/medians.tsv"
python3 "$suite/history.py" --cpu 7 --rotations 9 --lipan-only \
    --baseline "$BASE" --out-dir "$out/paired-history"
```

The [differential checks](../../../qualification/) passed all 81 corpus
schedules and 25,000 generated streams against tui-lipan 9ebf3c3.
Fragmentation fuzzing passed 100,000 runs with seed 849, a 2048-byte
limit and a fresh corpus from the 27 fixtures.
