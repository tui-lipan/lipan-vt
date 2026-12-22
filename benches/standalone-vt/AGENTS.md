# Standalone measurements

Use the [benchmark commands](README.md) from the repository root on Linux.
Keep one executable per engine. The four-engine build needs Zig for Ghostty.

- For a paired change, build the same harness against both revisions in separate
  target directories. Use `slim.py --baseline` to alternate the binaries.
  Use `history.py` for changing scrollback and `run.py` for the four-engine suite.
- Finish builds and tests before timing. Coordinate with other agents so only
  one timed suite runs on the machine at a time. Pick an allowed logical CPU
  with `--cpu` and use it for all rotations. The default CPU 6 may be unavailable.
- Check final state before comparing times. For the full suite inspect
  `verification.tsv` and explain exclusions. Investigate digest differences
  before claiming a speedup. Keep negative results.
- Keep scratch output under `target/`. Record revisions, hardware, toolchain,
  workload, read sizes, rotation count and raw samples alongside reported medians.
  Use the [experiment index](../../docs/experiments/README.md) for published findings.
- Report engine costs separately from PTY transport, rendering and display latency.
