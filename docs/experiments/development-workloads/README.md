# Development workloads and 0.2.0 qualification

We tested engine 55e6658 with the [harness at f78bac2](https://github.com/tui-lipan/lipan-vt/tree/f78bac2)
on Linux with a Ryzen 7 9700X and Rust 1.96.1. Timings exclude PTY transport
and display. See the [environment](environment.json), [engine verification](verification.tsv)
and [Rozi and Desktop exercise](../../rozi.md).

## Changing rows

Lipan led 13 of 15 whole-stream trials, 12 of 15 after history filled and
all 15 for active memory. Even unique rows used about 8.1 MiB. Sparse edits
help timestamps and progress fields, but cannot explain the unique-row result.
Markdown with short reads remains expensive. At 64 B the gap widened
after rollover. This mixed Unicode and ASCII stream warrants its own profile.

The [five deterministic inputs](../../../benches/standalone-vt/#changing-development-streams)
each contain 150,000 rows. Each row fits within 120 columns. Seven rotations
used a fresh process per engine and a 40-row screen with 50,000 history slots.
We checked the cursor, every retained line and a common suffix. Ghostty can
discard several rows at a time. Read [history lengths and RSS](history-summary.tsv)
alongside PSS, the increase in proportional process memory before extraction.
These figures do not predict the footprint of a complete multiplexer.

Rates are medians in MiB/s, Lipan / fastest other engine. Rollover covers the
last 100,000 rows. The last four columns give active PSS in MiB.

| Stream and bytes per read | Overall | Rollover | Lipan | Alacritty | Ghostty | Rio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Timestamp 64 | 938 / 651 | 959 / 953 | 3.60 | 139.92 | 50.66 | 48.81 |
| Timestamp 4096 | 1405 / 928 | 1482 / 1450 | 3.60 | 139.98 | 50.67 | 48.87 |
| Timestamp ≤63 | 613 / 416 | 627 / 536 | 3.60 | 139.92 | 50.67 | 48.81 |
| Compiler 64 | 638 / 437 | 663 / 553 | 5.50 | 139.92 | 50.72 | 48.81 |
| Compiler 4096 | 745 / 538 | 786 / 702 | 5.59 | 139.92 | 50.67 | 48.81 |
| Compiler ≤63 | 431 / 339 | 445 / 411 | 5.50 | 139.98 | 50.67 | 48.93 |
| Markdown 64 | 181 / 295 | 191 / 436 | 7.97 | 139.92 | 50.79 | 49.19 |
| Markdown 4096 | 467 / 352 | 507 / 513 | 6.75 | 139.92 | 50.73 | 49.21 |
| Markdown ≤63 | 145 / 217 | 153 / 288 | 7.87 | 139.92 | 50.85 | 49.19 |
| Localized 64 | 971 / 646 | 992 / 948 | 3.60 | 139.92 | 50.72 | 48.81 |
| Localized 4096 | 1462 / 904 | 1547 / 1392 | 3.60 | 139.92 | 50.67 | 48.81 |
| Localized ≤63 | 626 / 416 | 639 / 538 | 3.60 | 139.92 | 50.60 | 48.87 |
| Unique 64 | 1166 / 666 | 1413 / 977 | 8.11 | 139.92 | 50.67 | 48.81 |
| Unique 4096 | 1642 / 963 | 2170 / 1463 | 8.13 | 139.92 | 50.66 | 48.75 |
| Unique ≤63 | 676 / 418 | 755 / 530 | 8.11 | 139.92 | 50.60 | 48.81 |

Against the original vte implementation the [paired observations](history-raw.tsv)
range from essentially flat for unique rows at ≤63 B to +21.1% for timestamps
at 4096 B. Markdown improved 8–12%. Active PSS changed by −1.7% to +2.8%.
In the [longer rollover test](memory-rollover-summary.tsv), Lipan used 3.60 MiB
for ASCII and 17.77 MiB for styled rows. Ghostty rolled styled history faster
and reduced idle PSS to 4.60 MiB. We deferred compressed storage.

## Existing cases

Lipan led 62 of 67 eligible [fixed](fixed-summary.tsv) and [variable](variable-summary.tsv)
cases. The verification file is unchanged from the [previous round](../remaining-gaps/).
The two additional leads were btop at 4096 B and ≤8191 B. Competitor variation
contributed to both. Ghostty led the following five cases in MiB/s.

| Input | Lipan | Ghostty |
| --- | ---: | ---: |
| Changing lines 4096 B | 1819.82 | 1887.01 |
| CJK 64 B | 383.00 | 459.66 |
| CJK ≤15 B | 142.33 | 193.58 |
| CJK ≤31 B | 207.01 | 275.86 |
| CJK ≤63 B | 253.71 | 339.20 |

[Application replay](apps-summary.tsv), [observation](observe-summary.tsv),
[latency](latency-summary.tsv), [resize](resize-summary.tsv) and the additional
history cases are scored separately. Lipan completed one Git replay in 3.35 µs.
Ghostty finished a single btop faster (46.60 vs 48.15 µs), while Lipan led
sustained btop. Alacritty still led full viewport, status and repaint observation.

## Regressions and decisions

We alternated nine pairs for 113 cases against both [tui-lipan 9ebf3c3](rc-baseline-effects.tsv)
and [lipan-vt 5b6cc9b](rc-previous-effects.tsv). Background builds and fuzzing
can affect measurements. We checked selected cases on [another CPU](check-effects.tsv)
and [after the builds](quiet-effects.tsv). Percentages are medians of
100 × (candidate / reference − 1) within each pair. Lower times are better.

* Against 9ebf3c3, 21 pairs put changing lines up 2.8% at 64 B and 8.9%
  at 4096 B. Han validation during append improved CJK by 116% at 64 B
  and 53.9% at ≤31 B. Reusing validated UTF-8 prefixes helped large reads.
  Emoji at 4096 B gained 4.7%. Cursor-only observation fell from 82 to
  53 ns and single-character observation from 47 to 43 ns.
* Mixed ANSI at 64 B lost 0.4%, 4.1% and 2.8% across the three trials.
  The last run measured 387 vs 401 MiB/s, about 6 ns per read. Other read
  sizes did not show a consistent loss. Status updates took 1.8% longer
  in the last trial (419 vs 412 ns). We accept these small costs given
  the broader gains and keep both cases under observation. A whole-buffer
  synthetic emoji loss of 2.7% narrowed to 0.6%. Styled resize finished
  within 1% in the last trial.
* Relative to 5b6cc9b, plain 256 B and Neovim ≤8191 B dipped 5.4% and
  4.4% in the broad run. Against the release reference they gained 23.5%
  and 2.6% over 21 pairs. Single Git and btop replay times fell 11.5%
  and 10.4% against the original in the broad run.
* Routing all cached rows through shared patch construction [lost](refill-effects.tsv)
  5.6% and 4.3% on changing lines. Instead, refill a full slot directly
  when a patch cannot fit and find sparse ASCII changes eight bytes at a time.
  An [intermediate build](dev-baseline-effects.tsv) lost 11.8% on Neovim
  4096 B. Blank filling accounted for about a quarter of sampled cycles.
  Grouping colored erases in fours recovered that loss (+2.3% in 21 pairs).

All 81 fixture schedules, 25,000 generated differential streams and 100,000
fragmentation fuzz iterations passed with the [documented seed and limits](../../../qualification/).
We found no new correctness divergence or material slowdown against 9ebf3c3.
Small ranks and deltas can change with scheduling and executable placement.

## Reproduction

Follow the [reference build](../native-parser/#reproduction) at f78bac2.
Set BASE to the original bench-lipan executable. For PRIOR use a separate
5b6cc9b checkout with the same f78bac2 benchmark directory and its own
release target. Put all three paired binaries on the same filesystem
(tmpfs here). Run the competitive suite from the normal release directory.

```bash
suite=benches/standalone-vt
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release --manifest-path "$suite/Cargo.toml"
tmp=$(mktemp -d)
cp "$BASE" "$tmp/baseline"
cp "$PRIOR" "$tmp/previous"
cp "$CARGO_TARGET_DIR/release/bench-lipan" "$tmp/rc"
for ref in baseline previous; do
  python3 "$suite/slim.py" "$tmp/rc" --baseline "$tmp/$ref" --all \
    --cpu 7 --rotations 9 > "rc-$ref.tsv"
done
for trial in "check 5 15" "quiet 3 21"; do
  read -r name cpu count <<< "$trial"
  source "docs/experiments/development-workloads/$name-filter.sh"
  python3 "$suite/slim.py" "$tmp/rc" --baseline "$tmp/baseline" --all \
    --cpu "$cpu" --rotations "$count" --filter "$cases" > "$name.tsv"
done
python3 "$suite/run.py" --cpu 7 --out-dir "$tmp/four"
python3 "$suite/history.py" --cpu 7 --rotations 7 --baseline "$BASE" --out-dir "$tmp/four"
```
