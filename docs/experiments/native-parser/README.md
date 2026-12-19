# Native parser and short reads

Candidate [lipan-vt 19ba349](https://github.com/tui-lipan/lipan-vt/tree/19ba349183c4c34cb2eacdd2591bc06a4a6d348c)
uses a word scan for CSI parameters and a short line index for ASCII reads
through 1 KiB. Its reference is the original vte implementation in
[tui-lipan 9ebf3c3](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe/crates/lipan-vt).
The [environment](environment.json) records the release build, versions and host.
The benchmarks time the emulator directly, excluding PTY and rendering costs.

## Paired performance

Each workload ran in seven alternating pairs on logical CPU 7 of a Ryzen 7
9700X. The [raw observations](paired.tsv) include the state checked per process.
The [changes](paired-effects.tsv) use the median within-pair percentage change,
which may differ from the change between [independent medians](paired-summary.tsv)
when the machine is busy. Higher throughput and lower latency are better.

| Case | Unit | Reference | Candidate | Paired change | Candidate faster |
| --- | --- | ---: | ---: | ---: | ---: |
| CJK 64 B | MiB/s | 186.71 | 336.26 | +82.3% | 7/7 |
| CJK 4096 B | MiB/s | 1012.95 | 1166.63 | +15.7% | 7/7 |
| CJK variable ≤31 B | MiB/s | 134.66 | 158.03 | +17.4% | 7/7 |
| ASCII 512 B | MiB/s | 1308.14 | 1676.24 | +27.7% | 7/7 |
| ASCII 1024 B | MiB/s | 1597.04 | 1717.06 | +8.3% | 6/7 |
| Mixed ANSI 64 B | MiB/s | 409.46 | 369.16 | -4.1% | 1/7 |
| Mixed ANSI 128 B | MiB/s | 378.36 | 410.11 | +8.4% | 5/7 |
| Mixed ANSI 512 B | MiB/s | 403.58 | 408.48 | +2.7% | 4/7 |
| Mixed ANSI 4096 B | MiB/s | 487.88 | 489.21 | -0.4% | 2/7 |
| Bare CSI 16 B | MiB/s | 309.62 | 301.42 | -2.9% | 1/7 |
| Git recording | µs | 3.64 | 3.68 | +1.1% | 1/7 |
| ASCII single byte | ns/write | 13.13 | 12.89 | -1.2% | 6/7 |

All 113 cases matched on the selected final-state fields. The line index
improved the targeted ASCII sizes. Mixed ANSI at 128 B improved, and the
512 B loss observed at the previous checkpoint did not persist. Results
were less consistent at smaller sizes. On CPU 7, mixed ANSI at 16 B and
64 B lost 5.3% and 4.1%. The [second series](confirm.tsv) tested 22 selected
cases in 13 more pairs on CPU 6. Mixed ANSI there lost 0.6% at 16 B and gained
1.8% at 64 B. ASCII at 512 B and 1024 B gained 27.4% and 6.6%. CJK at 64 B
and variable reads up to 31 B gained 80.9% and 18.2%.

[Small losses](confirm-effects.tsv) appeared on both CPUs. Variable mixed
ANSI up to 15 B and bare CSI at 16 B lost 2.9% and 2.2% on CPU 6, with the
candidate slower in 11 and 12 of 13 pairs respectively. Variable Neovim up
to 15 B lost 1.8% in the median and was slower in all 13 pairs. The single
Cargo and Git recordings took about 0.04 µs longer each. These regressions
remain open. Full performance parity has not been established.

## Four-engine results

The [fixed](fixed-summary.tsv) and [variable](variable-summary.tsv) series used nine
rotations on CPU 7. Of the 67 cases eligible for ranking across all four
engines, lipan-vt led 52, Ghostty 13, Rio 2 and Alacritty 0.
The [verification table](verification.tsv) records exclusions and differences
in retained history, viewport styles and behavior. Repeated inputs and
small leads can affect the count. The following medians come from this
four-engine series, which ran separately from the paired comparison.

| Median MiB/s | lipan-vt | Alacritty | Ghostty | Rio |
| --- | ---: | ---: | ---: | ---: |
| CJK 64 B | 335.51 | 249.56 | 490.16 | 469.81 |
| CJK variable ≤31 B | 131.15 | 175.85 | 261.69 | 196.25 |
| CJK 4096 B | 1148.78 | 256.31 | 800.88 | 935.48 |
| ASCII 512 B | 1677.94 | 248.22 | 1894.69 | 1253.41 |
| ASCII 1024 B | 1733.46 | 247.60 | 2011.82 | 1279.75 |
| Mixed ANSI 64 B | 397.64 | 202.24 | 265.12 | 260.42 |
| Mixed ANSI 512 B | 393.76 | 219.38 | 277.56 | 283.78 |

[Active memory](memory-rollover-summary.tsv) was 3.60 MiB for 50,000 ASCII
history rows and 17.77 MiB for styled rows in five rotations. These are
process PSS increases above baseline. Ghostty retained slightly fewer rows
and reached 2.16 and 4.61 MiB after idle compression.
[Latency](latency-summary.tsv) over nine rotations was 12.8 ns per ASCII byte
and 37.5 ns per short styled write, amortized. Per-write percentiles include
timer overhead. [Application](apps-summary.tsv), [resize](resize-summary.tsv)
and [observation](observe-summary.tsv) results use nine, seven and seven
rotations respectively.

The process received SIGTERM after completing latency and before writing
any memory results. Memory, resize and observation were collected on resume.
The runner reconstructed verification from the completed four suites' saved
observations, reproducing their raw and summary files byte for byte. The
environment timestamp and load averages cover the resumed portion. The
four-engine variable series increments the random seed by 331 per rotation.
The paired runner uses a constant seed. Treat the two series separately,
particularly for fragmented CJK where the medians diverged.

## Reproduction

Use independent checkouts and target directories. From the candidate root,
set `TUI` to an absolute path to the pinned tui-lipan checkout. Build a copy
of its old package with the same standalone harness. The old manifest needs
its own benchmark lockfile because the original engine depends on vte.
The [reference lockfile](reference.lock) pins those dependencies.

```sh
suite=benches/standalone-vt
reference=$(mktemp -d)
cp -R "$TUI/crates/lipan-vt/." "$reference/"
mkdir -p "$reference/benches"
cp -R "$suite" "$reference/benches/"
cp docs/experiments/native-parser/reference.lock "$reference/$suite/Cargo.lock"
CARGO_TARGET_DIR="$reference/target" cargo build --locked --release \
  --manifest-path "$reference/$suite/Cargo.toml" -p bench-lipan
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release --manifest-path "$suite/Cargo.toml"
base="$reference/target/release/bench-lipan"
new="$CARGO_TARGET_DIR/release/bench-lipan"
python3 "$suite/slim.py" "$new" --baseline "$base" --all --cpu 7 --rotations 7 > paired.tsv 2> paired-summary.tsv
python3 "$suite/run.py" --cpu 7
cases='^(fixed (mixed (16|64|128|256|512|1024|4096)|plain (256|512|1024|4096)|cjk 64|bare 16|em 65536)$|variable (mixed (15|31|8191)|nvim 15|cjk 31) |latency lat-ascii-1b|app-single (git|cargo))'
python3 "$suite/slim.py" "$new" --baseline "$base" --all --cpu 6 --rotations 13 --filter "$cases" > confirm.tsv 2> confirm-summary.tsv
```

For each case pair observations by rotation, compute
`100 * (candidate / baseline - 1)` and take the median over pairs. A digest
at the end of a stream cannot establish equivalence for every intermediate
frame or reply. CPU pinning limits migration but does not stop other work
on the same core. Differences near the noise floor need further measurement.
