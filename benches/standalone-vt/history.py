#!/usr/bin/env python3
"""Measure changing development streams separately from the historical matrix."""
import argparse
import json
import os
from pathlib import Path
import statistics

import run

CASES = ["timestamp", "compiler", "markdown", "localized", "unique"]
READS = ["64", "4096", "variable63"]
METRICS = ["mib_s", "rollover_mib_s", "active_pss_kib", "active_rss_kib"]
FIELDS = ["input", "reads", "engine", "bytes", *METRICS, "history", "tail_digest"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target-dir", type=Path, default=Path(os.environ.get(
        "CARGO_TARGET_DIR", run.REPO_ROOT / "target")))
    parser.add_argument("--out-dir", type=Path, default=run.REPO_ROOT / "target" / "history")
    parser.add_argument("--cpu", type=int, default=6)
    parser.add_argument("--rotations", type=int, default=5)
    parser.add_argument("--lipan-only", action="store_true")
    parser.add_argument("--baseline", type=Path, help="Additional bench-lipan built with this harness")
    args = parser.parse_args()
    if args.rotations < 1:
        parser.error("--rotations must be positive")
    if not os.access("/proc/self/smaps_rollup", os.R_OK):
        parser.error("Linux smaps_rollup is required for PSS")
    cpu = args.cpu if args.cpu >= 0 else None
    bins = {name: args.target_dir / "release" / exe for name, exe in run.ENGINES
            if not args.lipan_only or name == "lipan-vt"}
    if args.baseline:
        bins["baseline"] = args.baseline
    env = run.collect_environment(bins, cpu)
    env["rotations"] = args.rotations
    raw, summary = [], []
    for case in CASES:
        expected = {}
        for reads in READS:
            trials = {name: [] for name in bins}
            for rotation in range(args.rotations):
                start = (rotation + len(summary) // len(bins)) % len(bins)
                order = list(bins)
                for name in order[start:] + order[:start]:
                    row = run.run_bin(bins[name], ["history", case, reads], cpu).split("\t")
                    engine = "lipan-vt" if name == "baseline" else name
                    if len(row) != 10 or row[:3] != [engine, case, reads]:
                        raise ValueError(f"Unexpected output for {name}: {row}")
                    state = row[3], row[9]
                    if state != expected.setdefault("common", state):
                        raise ValueError(f"Input size or last 49,000 lines differ for {name} {case} {reads}")
                    if row[8] != expected.setdefault(name, row[8]):
                        raise ValueError(f"History count changed for {name} {case} {reads}")
                    raw.append([rotation, case, reads, name, *row[3:]])
                    trials[name].append(list(map(float, row[4:8])))
            for name, samples in trials.items():
                medians = [round(statistics.median(col), 4) for col in zip(*samples)]
                size, digest = expected["common"]
                summary.append([case, reads, name, size, *medians, expected[name], digest])
            print(f"{case} {reads} verified", flush=True)
    env["loadavg_end"] = list(os.getloadavg())
    run.write_tsv(args.out_dir / "history-raw.tsv", ["rotation", *FIELDS], raw)
    run.write_tsv(args.out_dir / "history-summary.tsv", FIELDS, summary)
    (args.out_dir / "history-environment.json").write_text(json.dumps(env, indent=2) + "\n")


if __name__ == "__main__":
    main()
