# Independent parser qualification

These are direct engine measurements on a Linux Ryzen 7 9700X. The candidate
is lipan-vt [7171399](https://github.com/tui-lipan/lipan-vt/tree/7171399e3e064ceb94cf14f0bd87a79da504c61e).
The reference is the original lipan-vt 0.1.1 at
[tui-lipan 9ebf3c3](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe).
See [environment](environment.json) for toolchains and versions. All 113
workloads agreed on the runner's selected final-state fields across seven
alternating pairs. A digest at the end of a stream cannot establish equivalence
of every intermediate frame or reply.

## Paired performance

These are medians of the [seven paired measurements](paired.tsv) on logical
CPU 7. The change column uses the median percentage change within pairs. It
can differ from the change between [independent medians](paired-summary.tsv)
because the host ran other builds. For example, a 39% shift in the independent
medians for whole-buffer synchronized output shrinks to 0.2% within pairs.

| Input | Unit | Reference | Candidate | Paired change | Candidate faster |
| --- | --- | ---: | ---: | ---: | ---: |
| CJK 64 B | MiB/s | 182.83 | 330.99 | +78.0% | 7/7 |
| CJK variable ≤31 B | MiB/s | 132.59 | 158.80 | +19.8% | 7/7 |
| CJK 4096 B | MiB/s | 958.63 | 1118.52 | +14.2% | 7/7 |
| ASCII 512 B | MiB/s | 1226.88 | 1287.02 | +0.6% | 4/7 |
| ASCII 1024 B | MiB/s | 1580.13 | 1482.06 | −2.0% | 1/7 |
| Mixed ANSI 64 B | MiB/s | 376.38 | 355.29 | +0.9% | 4/7 |
| Mixed ANSI 128 B | MiB/s | 351.11 | 398.13 | +14.8% | 7/7 |
| Mixed ANSI 512 B | MiB/s | 398.17 | 366.28 | −7.3% | 2/7 |
| ASCII single byte | ns/write | 13.61 | 13.06 | −5.7% | 6/7 |

The native parser keeps split CJK runs in compact rows until a reader needs
expanded cells. Short SGR sequences use a word scan. That follow-up targeted
a repeatable loss for mixed ANSI at 64 bytes on the previous candidate.

A [second set](confirm.tsv) on CPU 6 selected 16 workloads for 13 more pairs.
CPU 6 was heavily loaded. It reproduced CJK gains (+68.9% fixed 64 B and
+21.8% variable ≤31 B) and the shorter ASCII latency (−7.8%). Mixed 128 B
gained 11%. Mixed 512 B still lost 1.7% (10/13 slower), with mixed 4096 B
down 0.8% (7/13 slower). The single-pass Git recording took 3.5% longer
(11/13 slower), and bare CSI at 16 B lost 2.6% (10/13 slower). Both were
also slower in all seven initial pairs. These small regressions remain open.
The loaded measurements cannot certify parity on an idle machine.

## Four-engine results

The separate [fixed](fixed-summary.tsv) and [variable](variable-summary.tsv)
series used nine rotations on CPU 7. Of the 67 cases where all engines were
eligible, lipan-vt led 50, Ghostty 14 and Rio 3. Thirteen additional inputs
have a semantic exclusion. The [verification table](verification.tsv) records
differences in retained history, viewport styles and behavior. Matching cases
with few final visible cells give limited evidence about intermediate frames.

| Median MiB/s | lipan-vt | Alacritty | Ghostty | Rio |
| --- | ---: | ---: | ---: | ---: |
| CJK 64 B | 335.21 | 251.57 | 496.78 | 463.71 |
| CJK variable ≤31 B | 160.04 | 186.19 | 280.98 | 219.79 |
| CJK 4096 B | 1152.99 | 262.45 | 790.54 | 895.58 |
| ASCII 512 B | 1282.51 | 247.16 | 1901.36 | 1257.16 |
| ASCII 1024 B | 1607.42 | 248.36 | 2001.87 | 1278.00 |

[Active memory](memory-rollover-summary.tsv) was 3.60 MiB for 50,000 ASCII
history rows and 17.77 MiB for styled rows, lowest of the four in five
rotations. These are process PSS increases above baseline. Ghostty retained
slightly fewer rows and reached 2.17 and 4.61 MiB after idle compression.
[Latency](latency-summary.tsv) over nine rotations was 12.7 ns per ASCII byte
and 35.5 ns per short styled write, amortized. Per-write percentiles include
timer overhead. [Application](apps-summary.tsv), [resize](resize-summary.tsv)
and [observation](observe-summary.tsv) results use nine, seven and seven
rotations respectively. Each case weights its workload equally. Contention,
small leads and repeated input patterns can change rankings.

## Reproduction

Use fresh checkouts and distinct target directories. From the candidate
root, set `BASE_REPO` to the absolute path of the tui-lipan baseline checkout.

```sh
suite=benches/standalone-vt
CARGO_TARGET_DIR="$BASE_REPO/target" cargo build --locked --release \
  --manifest-path "$BASE_REPO/$suite/Cargo.toml" -p bench-lipan
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release --manifest-path "$suite/Cargo.toml"
base="$BASE_REPO/target/release/bench-lipan"
new="$CARGO_TARGET_DIR/release/bench-lipan"
python3 "$suite/slim.py" "$new" --baseline "$base" --all --cpu 7 --rotations 7 > paired.tsv 2> paired-summary.tsv
python3 "$suite/run.py" --cpu 7
cases='^(fixed (mixed (16|64|128|512|1024|4096)|plain (256|512|1024|4096)|cjk 64|bare 16)$|variable (mixed 8191|cjk 31) |latency lat-ascii-1b|app-single git)'
python3 "$suite/slim.py" "$new" --baseline "$base" --all --cpu 6 --rotations 13 --filter "$cases" > confirm.tsv 2> confirm-summary.tsv
```

Compare paired observations with matching case and rotation. For each pair
compute `100 * (candidate / baseline - 1)`, then take the median across rotations.
Lower latency and memory are better. Higher throughput is better. The CPU
affinity limits migration but does not prevent other tasks running on the same
processor. The workloads cover emulation and API operations only. PTY latency,
rendering and whole-application memory need separate measurements.
