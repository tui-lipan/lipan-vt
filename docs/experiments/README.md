# Engine qualification

The [clustered write investigation](clustered-writes/) repeats the 0.2.0 and
0.2.1 latency comparison with two adapters and checks every wide cell.
Hosted Zen 3, Zen 5 and Intel runs add fragmented input and a build after 0.2.1.

The [0.2.1 qualification](release-0.2.1/) compares Ryzen and hosted EPYC,
traces the emoji and RGB regressions and separates adapter and engine gains.

The [fragmented input follow-up](fragmented-streams/) covers the five remaining
ingestion gaps, changing history and paired comparisons against 0.2.0.

The [0.2.0 qualification](development-workloads/) adds five development
streams with changing content, active memory, rollover and fresh comparisons.

See the [follow-up on the 15 remaining workloads](remaining-gaps/) for profiles,
paired regression checks and the next four-engine run.

Start with the [independent parser results](native-parser/). The four-engine
suite includes application recordings, resize, observation, memory and latency.
For correctness see [qualification](../../qualification/). The candidate
passed all 81 recorded schedules, 25,000 generated streams, and a 100,000-run
fragmentation fuzz campaign on Linux. We used the documented seed 849 and
the 27 VT fixtures with a maximum length of 2,048 bytes.

The baseline is [tui-lipan 9ebf3c3](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe).
See the [original experiment index](https://github.com/tui-lipan/tui-lipan/blob/9ebf3c3d336835adc4c13b026de904a9fc45effe/docs/terminal/README.md)
for historical replay, rendering, Unicode, PTY and scrollback investigations.

* The first decoder at ccd4e5d had nearly unchanged CJK throughput.
  A valid UTF-8 C1 control after a long ASCII prefix caused quadratic
  rescans. On a 4×17 screen with eight history rows, feeding 65,536
  copies of x followed by U+0085 took 1.43 seconds in a release probe.
  Decoding that prefix once reduced the time to 585 µs.
* [Compact Han rows](compact-han/) improved fragmented Unicode but exposed
  a loss on small ANSI reads. See also the [Rozi Desktop check](../rozi.md).
* [Short SGR scans](short-sgr/) improved small reads. Mixed ANSI at
  512 bytes, bare resets and Git replay needed closer inspection.
* In seven exploratory pairs on CPU 7, sharing the scan with longer CSI
  reads brought mixed 512-byte throughput to 402 vs 404 MiB/s. Raising the
  plain-line index threshold to 1 KiB gave 1,678 vs 1,294 MiB/s at 512 B
  and 1,732 vs 1,608 at 1 KiB. An additional branch for bare resets gained
  little on that case and slowed mixed 16 B by 6%. We discarded it.
  Raw trials cover [word scans](word.tsv), [threshold](threshold.tsv)
  and [the rejected branch](bare.tsv). These short runs guided the design.
* [Idle history](idle.md) examines memory, encoding and restore time.

Run the [differential harness](../../qualification/) for observable behavior.
The [four-engine runner](../../benches/standalone-vt/) verifies selected final
observations and records exclusions. The Competitive benchmarks workflow
archives this suite on engine pushes. Compare runs on the same host before
drawing conclusions about small differences. Shared CI machines vary.
