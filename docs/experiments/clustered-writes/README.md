# Clustered emoji writes in 0.2.1

The [qualification slowdown](../release-0.2.1/#observation-and-tradeoffs)
reproduced. On the released builds, 0.2.1 took about **3 ns more per
write** than 0.2.0. Matching the original adapter on both binaries made
the loss larger. The viewport and cursor agreed in every pair.

## Results

Ryzen 7 9700X, Linux x86-64 7.3.6, performance governor, Rust 1.96.1,
CPU 7, 22 December 2026. Each row has 24 pairs of fresh processes, with
order reversed every other pair. Builds and other scheduled benchmarks
were excluded while timing. Times are medians of batch averages, in
ns/write. Changes are medians of the 24 within-pair changes.

| Baseline → candidate | Baseline | Candidate | Change | Slower pairs |
| --- | ---: | ---: | ---: | ---: |
| [0.2.0 → 0.2.1, released adapters](release.tsv) | 64.11 | 67.11 | +4.70% | 21/24 |
| [0.2.0 → 0.2.1, original adapter](original.tsv) | 64.08 | 69.475 | +8.57% | 22/24 |
| [0.2.1 → length guard](bounded.tsv) | 69.525 | 69.05 | −0.49% | 10/24 |
| [0.2.1 → out-of-line prefix parser](call.tsv) | 69.56 | 67.415 | −3.26% | 2/24 |

The [driver](../../../benches/standalone-vt/crates/common/src/runner.rs)
warms a separate terminal for 400 calls. It seeds a 120×40 terminal
with 60 lines, enables DEC mode 2027, then times 4,000 calls to feed.
The [input](../../../benches/standalone-vt/crates/common/src/workloads.rs)
cycles eight emoji, including joined sequences, flags, modifiers and a
variation selector. Every 31st write is CRLF. Each other write contains
one complete cluster. The per-call timer pass and grid conversion are
outside the batch timer. This measures neither a PTY nor tail latency.

## Other processors

Hosted runs on 23 December 2026 repeated the comparison and added a
fragmented case. The first ran on an [EPYC 9V45](epyc-9v45/), which shares
the Zen 5 generation with the Ryzen. We reran the same commit once to sample
an older generation and got an [EPYC 7763](epyc-7763/), which is Zen 3.
A later run to test script changes landed on an [Intel Xeon 6975P-C](xeon-6975p/).
It measured the same engine sources. All three runs are kept. Each cell is the median of 200 within-pair changes, with the
number of slower pairs. The linked directories hold medians and raw samples.

| Released adapters, 0.2.0 → 0.2.1 | EPYC 7763 | EPYC 9V45 | Xeon 6975P-C |
| --- | ---: | ---: | ---: |
| Emoji, one cluster per write | +6.18 ns, +3.66% (141) | +3.11 ns, +3.73% (174) | +3.89 ns, +3.72% (183) |
| Emoji, fragmented, per read | +6.70 ns, +6.67% (194) | +5.15 ns, +9.92% (197) | +2.69 ns, +4.05% (192) |
| ASCII, one byte | −9.69 ns, −31.33% (0) | −4.74 ns, −28.89% (3) | −4.51 ns, −25.41% (2) |
| Han, three bytes | −9.90 ns, −25.37% (5) | −3.50 ns, −16.69% (7) | −4.48 ns, −19.75% (3) |

Whole clusters on the 7763 depend on order. Whichever binary runs first in a
pair is slower there, so the change is −0.64 ns with the baseline first and
+15.51 ns with the candidate first. Order is balanced and the two average
+7.44 ns, which supports the direction but not a precise size. The fragmented
case (+6.58 and +6.75 ns) and the other two hosts show little of this effect.

The loss also appears on all three with the original adapter on both binaries.
On the Ryzen that adapter made the loss larger. On both EPYCs it did not, and on
the Xeon the difference was under 1 ns. This again points to binary layout. The ASCII and Han gains hold. Fragmented input splits the
4,000 writes into 12,710 reads, so a cluster pays the cost more than once.

The checkout measured after 0.2.1 has the engine source of 0.3.0. Against 0.2.1
it leaves ASCII and Han level (at most +0.53%). Whole clusters are level on the 9V45,
1.14% faster on the Xeon and 2.34% faster on the 7763, with the same order effect.
Fragmented clusters cost another 5.71 ns (+5.30%, 186 slower) on the 7763 and
1.09 ns (+1.89%, 140 slower) on the 9V45, but 0.59 ns less (−0.83%, 65 slower) on the Xeon.
That change depends on the processor. We have not isolated the cause.

Every sample matched the published text, styled viewport and cursor. Fragmented
input reached the same state as whole clusters. The parser stays unchanged.
The cost is a few nanoseconds per read and no candidate has recovered it across
builds without giving up part of the gains. These runs did not repeat the two probes.
Hosted machines are shared and their frequency policy is not visible.
The fragmented case has not been timed on the Ryzen.

## Tradeoff

0.2.1 specializes one-byte ASCII and three-byte Han writes before
calling the parser. In the released pair, those controls improved by
33.15% and 23.87% respectively. The emoji writes miss both paths. Their
short reads still scan for control bytes, validate UTF-8 and reach
cluster handling through the revised printable-prefix parser. The
fast paths for repeated complete lines cannot combine separate calls.

Two probes used 0.2.1 with the original adapter. An explicit length guard
around the single-character path had little effect. Keeping the
printable-prefix parser out of line recovered part of the gap while
one-byte ASCII rose 0.59% (17/24 pairs). It leaves a residual loss and
changes code generation for all short reads. Even switching adapters
shifted the result with viewport conversion outside the timer. These
probes implicate short-read dispatch and binary layout but do not
isolate a single expensive instruction. Keep the ASCII and Han gains
and leave the parser unchanged. A future change should close the gap
across both builds and check fragmented input on another processor.

## Grid checks

All four tables agree on the emoji cursor (row 39, column 2, visible),
normalized text digest `67d2fe3b284d78ab` and styled viewport digest
`ff2c20c23cec7dff`. The two timing passes agreed in each process.
The [adapter test](../../../benches/standalone-vt/crates/bench-lipan/src/main.rs)
also checks the 0.2.1 grid against the actual input writes, including
retained rows, every combining scalar, wide leads, spacers, blank tails
and final cursor position.

## Reproduce

To repeat the first two comparisons with fragmented input and the current
engine, run [clustered.py](../../../benches/standalone-vt/README.md#clustered-writes-on-another-processor).
The commands below reproduce the original study, including the two probes.

From the repository root with Bash, Python 3 and Linux taskset, build
the tagged sources in separate directories. The two diagnostic edits
apply only to the extracted copies.

```bash
set -eo pipefail
out=$(mktemp -d)
suite=benches/standalone-vt
adapter=$suite/crates/bench-lipan/src/main.rs
for name in old release original bounded call; do
    tag=v0.2.1
    if [ "$name" = old ]; then tag=v0.2.0; fi
    dir=$out/$name
    mkdir "$dir"
    git archive "$tag" | tar -xf - -C "$dir"
    case "$name" in
        original|bounded|call) git show "v0.2.0:$adapter" > "$dir/$adapter" ;;
    esac
    case "$name" in
        bounded) sed -i 's/ground \&\& self.state.print_single(bytes)/ground \&\& bytes.len() <= 3 \&\& self.state.print_single(bytes)/' "$dir/src/engine/native.rs" ;;
        call) sed -i '/^    #\[inline\]$/{N;s/#\[inline\]\n    fn printable_prefix(/#[inline(never)]\n    fn printable_prefix(/;P;D;}' "$dir/src/engine/native/parser.rs" ;;
    esac
    cargo build --locked --release --manifest-path "$dir/$suite/Cargo.toml" \
        --target-dir "$dir/target" -p bench-lipan
done
bin=target/release/bench-lipan
for name in release original bounded call; do
    base=old
    case "$name" in bounded|call) base=original ;; esac
    python3 "$suite/slim.py" "$out/$name/$bin" --baseline "$out/$base/$bin" \
        --cpu 7 --rotations 24 --all --filter '^latency lat-(emoji-cluster|ascii-1b|cjk-3b)$' \
        > "$out/$name.tsv"
done
cargo test --locked --manifest-path "$suite/Cargo.toml" -p bench-lipan
```
