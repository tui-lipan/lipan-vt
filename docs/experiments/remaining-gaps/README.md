# Revisiting the 15 throughput gaps

[93c107c](https://github.com/tui-lipan/lipan-vt/tree/93c107c04633fd05d548cb98fef7ed14122e3efd)
led **60 of 67 eligible throughput cases** (89.6%) on a Ryzen 7 9700X.
Ghostty led five and Rio two. The [previous run](../native-parser/) had
52 wins. Seven of the eight gains came from different read sizes of the
same repeating line. The eighth was a bare CSI reset. These counts give
each read size equal weight. They say little about the mix in a real PTY.

**Release assessment.** Hold 0.2.0 for the paired losses below. All 113
workloads matched the selected final-state fields of both references.
Default and all-feature tests each passed 68 tests including the doctest.
Linux qualification passed 81 corpus schedules, 25,000 generated streams
and 100,000 fragmentation fuzz iterations (seed 849, 27 VT fixtures,
maximum length 2,048). The package passed a registry dry run.

## Four-engine results

MiB/s from nine rotations on CPU 7. A ≤ sign indicates variable reads.
The previous column comes from the earlier four-engine run. The fastest
peer column and winner use only the new run.

| Input and read size in bytes | Previous Lipan | Lipan | Fastest peer | Winner |
| --- | ---: | ---: | ---: | --- |
| Plain 128 | 1397.27 | 1762.44 | Ghostty 1610.34 | Lipan |
| Plain 192 | 1480.24 | 1803.26 | Ghostty 1681.59 | Lipan |
| Plain 256 | 1531.75 | 1999.49 | Ghostty 1730.99 | Lipan |
| Plain 384 | 1572.72 | 2058.04 | Ghostty 1826.88 | Lipan |
| Plain 512 | 1677.94 | 2170.06 | Ghostty 1894.46 | Lipan |
| Plain 1024 | 1733.46 | 2258.32 | Ghostty 1984.75 | Lipan |
| Plain 2048 | 1774.26 | 2644.82 | Ghostty 2054.18 | Lipan |
| Bare CSI 16 | 302.77 | 312.88 | Ghostty 305.34 | Lipan |
| Changing lines 4096 | 1806.50 | 1852.18 | Ghostty 2003.23 | Ghostty |
| CJK 64 | 335.51 | 349.66 | Ghostty 497.84 | Ghostty |
| CJK ≤15 | 122.52 | 131.70 | Ghostty 193.98 | Ghostty |
| CJK ≤31 | 131.15 | 187.06 | Ghostty 278.80 | Ghostty |
| CJK ≤63 | 199.36 | 229.36 | Ghostty 352.59 | Ghostty |
| btop 4096 | 325.55 | 340.61 | Rio 347.80 | Rio |
| btop ≤8191 | 322.42 | 342.74 | Rio 350.14 | Rio |

The [fixed](fixed-summary.tsv) and [variable](variable-summary.tsv) tables
cover 80 cases. Thirteen have semantic exclusions. The [verification
table](verification.tsv) is identical to the previous run. History lengths
still differ. For example, Lipan kept 2,000 rows on the plain, changing and
CJK cases above. Ghostty kept 1,854, 1,745 and 1,682 respectively.
Neovim and mixed ANSI up to 15 bytes both led by about 2%. Treat close
finishes as sensitive to host and build variation.

[Active PSS](memory-rollover-summary.tsv) above the process baseline was
lowest for both 50,000-row histories at 3.60 MiB plain and 17.77 MiB
styled over five rotations. Ghostty reached 2.16 and 4.61 MiB after
compression with slightly fewer retained rows. A future [idle history
experiment](../idle.md) should store independently compressed pages, cap
the decoded cache and measure resident pages, random cold reads, reflow
and first-scroll latency. Trimming allocations alone saved no PSS.

[Amortized writes](latency-summary.tsv) took 13.0 ns for ASCII, 23.6 ns
for CJK and 34.9 ns for short styled input. Alacritty led the first two.
Separate tables cover [applications](apps-summary.tsv), [resize](resize-summary.tsv)
and [observation](observe-summary.tsv). Each summary has an accompanying
raw TSV. Application replay uses the recorded geometry. For example,
Lipan led sustained btop there, while Rio led the two btop cases above.

## Paired regression checks

The [original reference](original-effects.tsv) is the vte engine in
tui-lipan 9ebf3c3. The [previous reference](previous-effects.tsv) is
independent lipan-vt 4501c6b. Each comparison alternated order over seven
pairs on CPU 7. [Confirmation](confirm-effects.tsv) used 13 pairs against
the original on CPU 5. Changes are median within-pair percentages.
Higher throughput and lower time are better.

| Workload | Metric | Original to candidate | Previous to candidate | Confirmation |
| --- | --- | ---: | ---: | ---: |
| Plain 512 B | MiB/s | +63.8% | +30.4% | +60.6% |
| Plain 1024 B | MiB/s | +42.0% | +33.4% | +38.2% |
| CJK 64 B | MiB/s | +87.2% | +3.6% | +87.9% |
| CJK ≤31 B | MiB/s | +38.3% | +18.6% | +37.0% |
| CJK ≤63 B | MiB/s | +57.0% | +9.6% | +57.2% |
| Unique RGB 64 B | MiB/s | +8.5% | +1.8% | +6.8% |
| Neovim ≤15 B | MiB/s | +1.6% | +3.6% | +1.3% |
| Mixed ANSI ≤15 B | MiB/s | +3.3% | +6.1% | −0.6% |
| Mixed ANSI 64 B | MiB/s | −5.1% | −1.0% | −0.1% |
| Bare CSI 16 B | MiB/s | +1.0% | +4.2% | +0.5% |
| Cargo single pass | µs | −4.5% | −9.2% | −3.9% |
| Changing lines 64 B | MiB/s | −3.5% | −3.2% | −3.6% |
| Emoji 4096 B | MiB/s | −3.7% | −3.5% | −2.1% |
| Git single pass | µs | +3.0% | −1.3% | +3.8% |
| Cursor damage | ns | +6.3% | +3.2% | +5.6% |
| Scroll region damage | ns | +1.5% | +0.6% | +2.2% |

Git improved against the independent build but took 3.78 vs 3.68 µs
against the original. It lost all 20 pairs against the original. Mixed
ANSI at 64 B lost five of seven pairs on CPU 7. On CPU 5 the median
difference was small and six of 13 pairs favored Lipan.

## What changed and where to look next

* [Rollover](rollover.md) reuses the oldest unedited patch when its bytes,
  width and attributes match the outgoing row. Changing lines still pay
  for patch comparison and storage. Try batching archival of dissimilar
  rows and moving the live ring once. Include 64-byte fragments and edits.
* Short reads skip line indexing below 16 bytes. The UTF-8 delimiter scan
  stops on 0xc2 so the decoder distinguishes C1 from printable scalars.
  On the previous build with CJK ≤31 B, feed, appending letters, printing
  Unicode and UTF-8 chunk validation accounted for 15.9%, 14.7%, 9.2% and
  7.5% of self samples. Try carrying validated scalar boundaries into
  compact row append. Preserve handling of combining marks and malformed
  suffixes.
* On btop 4096 B, Unicode writes accounted for 21.7% of samples and width
  lookup for 5.6%. [One-column box and block glyphs](box.tsv) outside
  cluster mode gained 4.1% in isolation. Next measure contiguous styled
  runs. On emoji 4096 B both engines spent about 17% in Unicode printing
  and 16% in history record writes. The profile did not isolate the loss.
* Standalone SGR 1 sets bold directly, avoiding a style transition lookup.
  The Git recording uses many separate color changes. Compare a cold style
  cache with sustained replay before changing cache size.
* The damage timer starts after feed. The scroll-region test copies 38
  rows. Viewport synchronization and color conversion account for about
  89% of samples. A [two-row inline buffer](pair.tsv) cut cursor-only time
  30.9% but increased single-character time 5.6% and slowed mixed 16 B
  by 5.1%. We dropped it. Try producing the old and new cursor spans
  directly when no other damage is pending.

## Discarded changes and measurement limits

[10a3120](rejected-effects.tsv) let all fragments through 64 bytes enter
the short parser. Unique RGB at 64 bytes lost 50.9% against 4501c6b.
The short path applied adjacent color changes independently. The final
cutoff is 32 bytes for mixed Unicode and escapes, preserving RGB batching
on larger reads. Replacing memchr2 with two searches on tiny synchronized reads
also hurt Neovim. Restoring the original search and adding the bold
shortcut recovered both Neovim and Cargo in the [combined trial](combined.tsv).

The larger RGB losses on 10a3120 depended on executable placement. In a
[control](mapping.tsv), the release file and a symlink to it gave about
600 MiB/s for unique RGB 4096 B. A byte-identical copy in tmpfs gave
about 790 MiB/s, even with identical argument lengths. The cause remains
unknown. The 64-byte loss persisted with both files. We compared the final
builds from tmpfs for paired runs and used the regular Cargo target directory
for all four engines. A [location check](location.tsv) on the final build
had substantial load variation. Small shifts need quiet-host replication.

## Reproduction

See the [environment](environment.json) and use the [reference build
instructions](../native-parser/#reproduction) for 9ebf3c3. Build 4501c6b in
a separate checkout with the same locked harness. From 93c107c run the
following with BASE and PRIOR set to those two release binaries. Use a
temporary directory on the same filesystem for all three copies.

```sh
suite=benches/standalone-vt
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release --manifest-path "$suite/Cargo.toml"
tmp=$(mktemp -d)
cp "$BASE" "$tmp/original"
cp "$PRIOR" "$tmp/previous"
cp "$CARGO_TARGET_DIR/release/bench-lipan" "$tmp/new"
for ref in original previous; do
  python3 "$suite/slim.py" "$tmp/new" --baseline "$tmp/$ref" --all \
    --cpu 7 --rotations 7 > "$ref.tsv"
done
cases='^fixed (changing-lines (64|4096)|plain (64|512|1024)|cjk (64|4096)|unique (64|4096)|random-rgb 4096|mixed (16|64|512)|emoji (256|4096)|bare 16)$|^variable (nvim (15|31)|mixed 15|cjk (15|31|63)|emoji 8191) |^app-single (cargo|git)|^observe damage-(cursor-only|single-char|scroll-region)|^latency lat-ascii-1b'
python3 "$suite/slim.py" "$tmp/new" --baseline "$tmp/original" --all \
  --cpu 5 --rotations 13 --filter "$cases" > confirm.tsv
python3 "$suite/run.py" --cpu 7
```

For each case and rotation compute `100 * (candidate / baseline - 1)`
and take the median across rotations. Raw pairs are in [original.tsv](original.tsv),
[previous.tsv](previous.tsv), [confirm.tsv](confirm.tsv) and [rejected.tsv](rejected.tsv).
Variable reads use a fixed seed in paired runs. The competitive runner adds
331 per rotation. Keep the two series separate.

For the initial profiles use 18 repetitions on CPU 7 of the previous
build with `perf record -e cycles:u -c 250000` and the arguments
`variable cjk 31 56789123` or `fixed btop 4096`. For the remaining losses
use 30 repetitions on CPU 5 at a period of 100,000 cycles per sample.
Pass `--corpus-dir benches/standalone-vt/corpus` and report self samples
with `perf report --stdio --no-children --sort symbol`. Whole-process
sampling includes input generation and verification outside the benchmark
timer. Inlining affects symbol attribution.
