# Migration checkpoint before the short-read follow-up

Candidate [3eb0745](https://github.com/tui-lipan/lipan-vt/tree/3eb074587acc94f66a3fe8c572afe2bc73c12118) (tui-lipan ea2937f0 before subtree extraction)
used the native parser, compact live Han runs and deferred row-width checks.
The [baseline](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe/benches/standalone-vt)
used the previous vte parser. These are exploratory measurements. Concurrent
builds interfered with both CPU 6 and CPU 4. In the first seven pairs the
medians for the emoji resize differed by 52%, but the median within-pair
difference was only 1%. Avoid ranking engines from these runs.

* [All workloads](paired.tsv) used CPU 6, seven paired rotations and 113 cases.
  The final state fields checked by the runner agreed throughout. The four-engine
  suite used default rotations on the same core. Its [environment](environment.json)
  records the host, build tools and competitor versions.
* [CPU 4](confirm.tsv) tested 16 selected cases in 13 more pairs under load.
  CJK at 64 bytes gained 62% (13 of 13), but ANSI mixed at 64 bytes lost 4.7%
  (10 of 13 slower) and single-byte ASCII latency rose 4.2% (12 of 13 slower).
* [CPU 7](cpu7.tsv) had less interference. In 11 pairs the same CJK case gained
  76% (11 of 11), with variable reads up to 31 bytes gaining 19% (10 of 11).
  Mixed ANSI at 64 bytes lost 3.6% (11 of 11 slower). Single-byte ASCII latency
  was flat (0.3% lower, 6 of 11 faster). Percentages here are medians of
  individual paired differences relative to baseline. The summary files give
  separate medians per binary.

The repeated loss on short ANSI prompted a follow-up to scan SGR parameters in
eight-byte words. A scratch build disabling inlining of the short parser had
inconsistent effects and was discarded. During the earlier CJK work, keeping
the old padding check expanded the row immediately and lost most of the benefit
of deferred cells. Checking the encoded spacer directly avoided that expansion.
In five paired rotations the version checking Han character ranges as decoded
scalars reached 286 MiB/s at 64 bytes. Checking the already validated UTF-8
triples reached 305 MiB/s. Those two short experiments used an earlier parser
and separate runs and only informed implementation choices.

## Reproduction

Build the original benchmark in the baseline checkout. For this intermediate
revision, copy the candidate package to a clean directory, copy the independent
`benches/standalone-vt` harness from lipan-vt commit `7171399` into it, and
build the four binaries as described in the benchmark README. From the
candidate's `benches/standalone-vt` directory, set `BASE` and `NEW` to the
absolute paths of the two release `bench-lipan` executables. Use the same
`CARGO_TARGET_DIR` as the candidate build for the four-engine run.

```sh
python3 slim.py "$NEW" --baseline "$BASE" --all --cpu 6 --rotations 7 > paired.tsv 2> paired-summary.tsv
python3 run.py --cpu 6
cases='^(fixed (mixed (16|64|128)|plain (512|1024|2048)|cjk 64)$|variable (plain 15|mixed 31|cjk 31) |latency lat-(ascii|emoji|styled)|resize resize-(emoji|cjk)|app-sustained git)'
python3 slim.py "$NEW" --baseline "$BASE" --all --cpu 4 --rotations 13 --filter "$cases" > confirm.tsv 2> confirm-summary.tsv
python3 slim.py "$NEW" --baseline "$BASE" --all --cpu 7 --rotations 11 --filter "$cases" > cpu7.tsv 2> cpu7-summary.tsv
```
