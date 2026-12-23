#!/usr/bin/env python3
"""Repeat the paired clustered-write study on this machine.

Extracts v0.2.0, v0.2.1 and the current commit, gives them the same benchmark
harness, builds bench-lipan for each and alternates the binaries with slim.py.
"""
import argparse
import csv
import hashlib
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import run

SUITE = "benches/standalone-vt"
COMMON = f"{SUITE}/crates/common"
ADAPTER = f"{SUITE}/crates/bench-lipan/src/main.rs"
ENGINE = ["src", "Cargo.toml", "Cargo.lock"]
CASES = ["lat-emoji-cluster", "lat-emoji-fragmented", "lat-ascii-1b", "lat-cjk-3b"]
PUBLISHED = run.REPO_ROOT / "docs/experiments/clustered-writes/original.tsv"
MIN_PAIRS = 24

# Build name: engine revision and the revision supplying the adapter. Names
# share one length so embedded source paths do not shift the binary layout.
BUILDS = {
    "v020-adapter020": ("v0.2.0", "v0.2.0"),
    "v021-adapter021": ("v0.2.1", "v0.2.1"),
    "v021-adapter020": ("v0.2.1", "v0.2.0"),
    "head-adapter021": ("HEAD", "v0.2.1"),
}
PAIRS = {
    "release": ("v020-adapter020", "v021-adapter021"),
    "original": ("v020-adapter020", "v021-adapter020"),
    "current": ("v021-adapter021", "head-adapter021"),
}


def git(*args):
    return subprocess.check_output(["git", "-C", str(run.REPO_ROOT), *args])


def revisions():
    """Resolve every revision, refusing an engine that HEAD does not describe."""
    resolved = {}
    for rev in sorted({rev for build in BUILDS.values() for rev in build}):
        try:
            resolved[rev] = git("rev-parse", "--verify", "--quiet", f"{rev}^{{commit}}").decode().strip()
        except subprocess.CalledProcessError:
            raise SystemExit(f"Missing {rev}. Fetch it with git fetch --tags, adding --unshallow in a shallow clone")
    if dirty := git("status", "--porcelain", "--", *ENGINE).decode():
        raise SystemExit(f"Commit engine changes first, HEAD must identify the engine:\n{dirty}")
    return resolved


def extract(tree, commit, adapter_commit):
    """Archive one commit, then replace only the shared harness and adapter."""
    tree.mkdir()
    archive = subprocess.Popen(["git", "-C", str(run.REPO_ROOT), "archive", commit], stdout=subprocess.PIPE)
    subprocess.run(["tar", "-xf", "-", "-C", str(tree)], stdin=archive.stdout, check=True)
    archive.stdout.close()
    if archive.wait():
        raise SystemExit(f"git archive {commit} failed")
    shutil.rmtree(tree / COMMON)
    shutil.copytree(run.REPO_ROOT / COMMON, tree / COMMON)
    (tree / ADAPTER).write_bytes(git("show", f"{adapter_commit}:{ADAPTER}"))


def check_overlay(tree, commit):
    """Return files that differ from the commit, failing on any outside the harness."""
    committed = {}
    for entry in git("ls-tree", "-r", "-z", commit).split(b"\0")[:-1]:
        info, path = entry.split(b"\t", 1)
        committed[os.fsdecode(path)] = info.split()[2].decode()
    actual = {}
    for path in tree.rglob("*"):
        if path.is_symlink() or path.is_file():
            data = os.fsencode(os.readlink(path)) if path.is_symlink() else path.read_bytes()
            blob = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
            actual[path.relative_to(tree).as_posix()] = blob
    changed = sorted(p for p in committed.keys() | actual.keys() if committed.get(p) != actual.get(p))
    if stray := [p for p in changed if p != ADAPTER and not p.startswith(f"{COMMON}/")]:
        raise SystemExit(f"Overlay changed files outside the harness in {tree}: {', '.join(stray)}")
    return changed


def build(work, name, jobs):
    log = work / f"{name}.log"
    with log.open("w") as out:
        status = subprocess.run(
            ["cargo", "build", "--locked", "--release", "--jobs", str(jobs), "-p", "bench-lipan",
             "--manifest-path", str(work / name / SUITE / "Cargo.toml"),
             "--target-dir", str(work / f"{name}-target")],
            cwd=run.REPO_ROOT, stdout=out, stderr=subprocess.STDOUT).returncode
    if status:
        raise SystemExit(f"Building {name} failed:\n{log.read_text()}")
    return work / f"{name}-target/release/bench-lipan"


def expected_states():
    """Take states from the published study. Splitting reads must not change one."""
    with PUBLISHED.open(newline="") as table:
        states = {row["case"]: row["state"] for row in csv.DictReader(table, delimiter="\t")}
    states["latency lat-emoji-fragmented"] = states["latency lat-emoji-cluster"]
    return {f"latency {case}": states[f"latency {case}"] for case in CASES}


def compare(name, bins, cpu, rotations, out_dir):
    """Run one pair through slim.py and return its raw samples."""
    raw = out_dir / f"{name}.tsv"
    baseline, candidate = (bins[build] for build in PAIRS[name])
    with raw.open("w") as out:
        status = subprocess.run(
            [sys.executable, str(run.SUITE_DIR / "slim.py"), str(candidate), "--baseline", str(baseline),
             "--cpu", str(cpu), "--rotations", str(rotations), "--all", "--paired",
             "--filter", f"^latency ({'|'.join(CASES)})$"],
            stdout=out, stderr=subprocess.PIPE, text=True)
    if status.returncode:
        raise SystemExit(f"Pair {name} failed:\n{status.stderr}")
    with raw.open(newline="") as table:
        return list(csv.DictReader(table, delimiter="\t"))


def check_states(name, rows, expected, rotations):
    for row in rows:
        if row["state"] != expected[row["case"]]:
            raise SystemExit(f"State digest mismatch in {name}, {row['case']} ({row['binary']}): "
                             f"{row['state']}, expected {expected[row['case']]}")
    if len(rows) != 2 * rotations * len(CASES):
        raise SystemExit(f"Pair {name} has {len(rows)} samples, expected {2 * rotations * len(CASES)}")


def summarize(name, rows):
    """Reduce samples to medians and within-pair changes, one row per case.

    The two last columns split the change by which binary ran first. If they
    disagree, position in the pair matters and the pooled median is less certain.
    """
    values, first = {}, {}
    for row in rows:
        first.setdefault((row["case"], row["rotation"]), row["binary"])
        values.setdefault(row["case"], {}).setdefault(row["binary"], {})[row["rotation"]] = float(row["value"])
    for case, sides in values.items():
        pairs = [(old, sides["candidate"][rotation]) for rotation, old in sides["baseline"].items()]
        by_first = {"baseline": [], "candidate": []}
        for rotation, old in sides["baseline"].items():
            by_first[first[case, rotation]].append(sides["candidate"][rotation] - old)
        yield [
            name, case, "ns/write", len(pairs),
            f"{statistics.median(old for old, _ in pairs):.3f}",
            f"{statistics.median(new for _, new in pairs):.3f}",
            f"{statistics.median(new - old for old, new in pairs):+.3f}",
            f"{statistics.median((new / old - 1) * 100 for old, new in pairs):+.2f}",
            sum(new > old for old, new in pairs),
            sum(new == old for old, new in pairs),
            *(f"{statistics.median(changes):+.3f}" for changes in by_first.values()),
        ]


def main():
    allowed = os.sched_getaffinity(0)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cpu", type=int, default=max(allowed),
                        help="Logical CPU for every trial, -1 to skip pinning (default: last allowed)")
    parser.add_argument("--rotations", type=int, default=200,
                        help=f"Process pairs per case, even, at least {MIN_PAIRS} to report (default: %(default)s)")
    parser.add_argument("--jobs", type=int, default=int(os.environ.get("CARGO_BUILD_JOBS", len(allowed))),
                        help="Cargo jobs shared by all concurrent builds")
    parser.add_argument("--out-dir", type=Path, default=run.REPO_ROOT / "target/clustered-writes")
    parser.add_argument("--keep-work", action="store_true", help="Keep extracted sources and binaries")
    args = parser.parse_args()
    if args.cpu >= 0 and args.cpu not in allowed:
        parser.error(f"--cpu must be one of {sorted(allowed)}")
    if args.rotations < 2 or args.rotations % 2:
        parser.error("--rotations must be even so that each binary goes first equally often")
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if args.out_dir.exists() and any(args.out_dir.iterdir()):
        parser.error(f"{args.out_dir} already has results, choose another --out-dir")

    commits = revisions()
    expected = expected_states()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (run.REPO_ROOT / "target").mkdir(exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="clustered-work-", dir=run.REPO_ROOT / "target"))
    print(f"Building in {work}", flush=True)
    overlays = {}
    for name, (engine, adapter) in BUILDS.items():
        extract(work / name, commits[engine], commits[adapter])
        overlays[name] = check_overlay(work / name, commits[engine])
    workers = min(len(BUILDS), args.jobs)
    with ThreadPoolExecutor(workers) as pool:
        built = pool.map(lambda name: build(work, name, args.jobs // workers), BUILDS)
        bins = dict(zip(BUILDS, built))
    for name, (engine, _) in BUILDS.items():
        if check_overlay(work / name, commits[engine]) != overlays[name]:
            raise SystemExit(f"The build changed sources in {work / name}")

    # Everything is built. Reject a wrong grid before spending time on samples.
    cpu = args.cpu if args.cpu >= 0 else None
    for name, binary in bins.items():
        for case in CASES:
            state = ",".join(run.run_bin(binary, ["latency", case], cpu).split("\t")[10:14])
            if state != expected[f"latency {case}"]:
                raise SystemExit(f"State digest mismatch in {name}, {case}: {state}")

    env = run.collect_environment(bins, cpu)
    for key in ("engines", "zig", "ghostty_vt_optimize", "ghostty_vt_cpu"):
        del env[key]
    env["rustc_verbose"] = "; ".join(run.cmd_output(["rustc", "-vV"], cwd=run.REPO_ROOT).splitlines())
    env["rotations"] = args.rotations
    env["reportable"] = args.rotations >= MIN_PAIRS
    env["harness_uncommitted"] = bool(git("status", "--porcelain", "--", SUITE))
    env.update({f"revision {rev}": commit for rev, commit in commits.items()})
    for name, binary in bins.items():
        env[f"binary {name} sha256"] = hashlib.sha256(binary.read_bytes()).hexdigest()
        env[f"overlay {name}"] = ",".join(overlays[name])

    def save_environment():
        run.write_tsv(args.out_dir / "environment.tsv", ["key", "value"], [list(item) for item in env.items()])

    save_environment()
    start = time.monotonic()
    samples = {name: compare(name, bins, args.cpu, args.rotations, args.out_dir) for name in PAIRS}
    env["timed_seconds"] = f"{time.monotonic() - start:.1f}"
    env["loadavg_end"] = list(os.getloadavg())
    save_environment()

    summary = []
    for name, rows in samples.items():
        check_states(name, rows, expected, args.rotations)
        summary.extend(summarize(name, rows))
    header = ["pair", "case", "unit", "pairs", "baseline_median", "candidate_median",
              "median_change_ns", "median_change_pct", "slower_pairs", "tied_pairs",
              "change_ns_baseline_first", "change_ns_candidate_first"]
    run.write_tsv(args.out_dir / "summary.tsv", header, summary)
    for row in [header, *summary]:
        print(*row, sep="\t")
    if not env["reportable"]:
        print(f"Smoke test only: fewer than {MIN_PAIRS} pairs. Do not report these times.")
    print(f"Timed for {env['timed_seconds']} s. Results are in {args.out_dir}")
    if not args.keep_work:
        shutil.rmtree(work)


if __name__ == "__main__":
    main()
