#!/usr/bin/env python3
"""Compare local bench-lipan binaries using short, repeatable workloads."""
import argparse
import csv
import re
import statistics
import sys
from pathlib import Path

import run

# Newer than the published four-engine suite, so older binaries lack these cases.
PAIRED_LATENCY_CASES = ["lat-emoji-fragmented"]

# CLI arguments, metric, index of metric and indices of final state fields.
def cases(all_cases, paired=False):
    fixed = [(x, y) for x, y, _ in run.FIXED_CASES] if all_cases else [
        ("cjk", 64), ("plain", 512), ("plain", 1024), ("mixed", 4096), ("cjk", 4096)
    ]
    for name, size in fixed:
        yield f"fixed {name} {size}", "MiB/s", 5, (6, 7, 10, 11, 12, 13)
        if not all_cases and name == "cjk" and size == 64:
            yield "variable cjk 31 56789123", "MiB/s", 7, (8, 9, 11, 12, 13, 14)
    if all_cases:
        for name, size, seed in run.VARIABLE_CASES:
            yield f"variable {name} {size} {seed}", "MiB/s", 7, (8, 9, 11, 12, 13, 14)
        for app in run.APP_IDS:
            yield f"app-single {app}", "us", 5, range(9, 16)
            yield f"app-sustained {app}", "MiB/s", 6, range(7, 14)
        for name in run.RESIZE_CASES:
            yield f"resize {name}", "ms/narrow", 3, range(5, 14)
        for name in run.OBSERVE_CASES:
            if name.startswith("extract-"):
                yield f"observe {name}", "ms", 2, range(4, 9)
            else:
                yield f"observe {name}", "ns", 2, range(3, 8)
    latency = run.LATENCY_CASES if all_cases else ["lat-ascii-1b", "lat-cjk-3b", "lat-styled-small"]
    if paired:
        latency = [*latency, *PAIRED_LATENCY_CASES]
    for name in latency:
        yield f"latency {name}", "ns/write", 4, (10, 11, 12, 13)
    for name in ["mem-ascii-50k", "mem-styled-50k"]:
        yield f"memory {name}", "KiB", 6, (13, 14, 15, 16)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--cpu", type=int, default=6)
    parser.add_argument("--rotations", type=int, default=5)
    parser.add_argument("--all", action="store_true", help="Compare every workload")
    parser.add_argument("--paired", action="store_true",
                        help="Add cases missing from the four-engine suite and older binaries")
    parser.add_argument("--filter", type=re.compile, help="Regular expression matching the case name")
    args = parser.parse_args()
    workloads = [c for c in cases(args.all, args.paired) if not args.filter or args.filter.search(c[0])]
    if not workloads:
        parser.error("no matching cases")
    if args.rotations < 1:
        parser.error("--rotations must be positive")

    bins = {"candidate": args.binary}
    if args.baseline:
        bins = {"baseline": args.baseline, **bins}
    cpu = args.cpu if args.cpu >= 0 else None
    samples = {case: {name: [] for name in bins} for case, *_ in workloads}
    expected = {}
    out = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    out.writerow(["case", "unit", "binary", "rotation", "value", "state"])
    for rotation in range(args.rotations):
        for index, (case, unit, metric, keys) in enumerate(workloads):
            order = reversed(bins) if (index + rotation) % 2 else bins
            for name in order:
                row = run.run_bin(bins[name], case.split(), cpu).split("\t")
                state = ",".join(row[key] for key in keys)
                out.writerow([case, unit, name, rotation, row[metric], state])
                if state != expected.setdefault(case, state):
                    raise SystemExit(f"State changed for {case} ({name}, rotation {rotation})")
                samples[case][name].append(float(row[metric]))

    print("case", "unit", *bins, sep="\t", file=sys.stderr)
    for case, unit, *_ in workloads:
        medians = (f"{statistics.median(v):.2f}" for v in samples[case].values())
        print(case, unit, *medians, sep="\t", file=sys.stderr)


if __name__ == "__main__":
    main()
