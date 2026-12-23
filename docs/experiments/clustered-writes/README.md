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
