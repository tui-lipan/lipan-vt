# Rozi integration on Linux

## Height changes after 0.3.0

We resized programs in private Rozi panes on published 0.3.0 and on e96b775,
which has the current [height rules](architecture.md#height-changes). Both used
Rozi and Rozi Desktop at a2d4dad7 with tui-lipan 0.59.0. Each candidate lockfile
resolved the local crate.

| Program and resize | 0.3.0 | Candidate |
| --- | --- | --- |
| fzf inline list, shorter and taller twice | all 9 output rows above it lost | all 9 kept |
| 12 wrapped blocks of text, shorter and wider | 5 kept | 12 kept |
| Wrapped Bash command, prompt marked with OSC 133 | redrawn cleanly | same |
| Wrapped Bash command, unmarked prompt, cursor at its start | 1 stale row above | 2 stale rows above |
| Vim on the alternate screen | redrawn cleanly | same |
| Vim forced onto the primary screen | 76 lines with scrollback | 84 lines |

The unmarked prompt and Vim on the primary screen show the cost of keeping text.
A program that redraws the primary screen leaves more old rows in history,
unless it marks its prompt.

The server and client pane state agreed in every case. On the candidate, Desktop
in a headless Sway with software rendering showed the same text as the terminal
client. The session scrollback test and Rozi's pane replay passed. The replay
still has to move its cursor to the bottom row before a resize. Only rows above
the cursor can scroll into history, so a cursor near the top can still lose the
last rows. This check covers Linux and Bash, not zsh, fish or other systems.

## 0.2.1

Both Rozi clients at 2e163b7 and tui-lipan eae46b6b passed with lipan-vt
3c90370. Each scratch lockfile resolved one local 0.2.1. Both offline
builds and the session scrollback test passed. The private Sway check
below used a 1280×720 headless output, pixman and llvmpipe over Vulkan.
The 1276×692 Desktop frame showed Japanese, the globe and accented text.
After Desktop detached, Neovim reached line 801 and quitting restored
the 1,024 ordered records with decomposed accents and the return marker.
This check covers a Linux PTY and software rendering. Hardware acceleration
and input-to-display latency remain unmeasured.

## 0.2.0 release candidate

We repeated the checks below with Rozi and Rozi Desktop at the same 0.4.0
revision, tui-lipan eae46b6b and lipan-vt 55e6658. For this run, patch the
framework's Git source for lipan-vt to the local candidate in both scratch
workspaces. Verify one 0.2.0 package per lockfile. Both builds and the session
scrollback test passed. The captured software-rendered Desktop frame showed
Japanese text, accented characters and a globe. Neovim reached line 801.
All 1,024 primary records returned in order followed by the expected marker.
This exercises a Linux PTY and headless Sway. It does not measure GPU latency.

## Earlier check and reproduction

Tested tui-lipan `40bdb4fc431255a7ba204295ed429383b3a868df` (lipan-vt 0.2.0)
with Rozi and Rozi Desktop 0.4.0 at `2e163b7ffd3ba53532c06f8ec49d407b06e97ff5`.
The CLI and Desktop lockfiles each resolved one Git dependency at
[lipan-vt 19ba349](https://github.com/tui-lipan/lipan-vt/tree/19ba349183c4c34cb2eacdd2591bc06a4a6d348c).
The same check also passed before extraction at tui-lipan ea2937f0. It covers a real PTY,
Desktop attachment to a running full-screen program, terminal resize,
navigation, alternate-screen exit and primary history recovery.

Both builds and the session scrollback test passed. The 1276×692 Desktop
capture showed the Japanese text, globe emoji, accented letter and numbered
rows in Neovim 0.12.6. After Desktop detached, the session jumped to line
801 and restored all 1,024 records in order on exit, including decomposed
accents. The frame used llvmpipe software rendering. Hardware acceleration,
other operating systems and input latency were outside this check.

## Reproduce

The framework revision was a local integration checkpoint. Use a
tui-lipan checkout with its lipan-vt dependency pinned to 19ba349 and
the Rozi revision above. The offline commands assume a populated Cargo cache.
In Rozi, put a
`[patch.crates-io]` entry `tui-lipan = { path = "/absolute/path/to/tui-lipan" }`
in `.cargo/config.toml`. Build both clients together with Rust 1.96.1.
Check both generated lockfiles for the local lipan-vt version.

```sh
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=10 CARGO_INCREMENTAL=0
cargo build --offline --bin rozi
cargo build --offline --manifest-path desktop/Cargo.toml
cargo test --locked --offline --test session_suite session_scrollback
```

With a disposable home, XDG directories and working directory, prepare
the following Bash workload. The input file has 801 lines.

```bash
printf 'VT-READY 東京 こんにちは 🌍 e\u0301\n' > qt.txt
seq 1 800 | sed 's/^/界-line-/' >> qt.txt
cat >workload <<'WORK'
for i in {1..1024}; do printf '\033[32mrecord-%04d 東京 e\u0301\033[m\n' "$i"; done
nvim --clean -n -i NONE qt.txt
printf 'VT-RETURNED\n'
exec sleep 180
WORK

lab=$(mktemp -d /tmp/rz.XXXXXX)
bin="$CARGO_TARGET_DIR/debug"
rozi_cli() { "$bin/rozi" --runtime-dir "$lab" "$@"; }
rozi_session() { rozi_cli --session vt-qual "$@"; }
rozi_cli sessions new vt-qual --detach --no-resurrect
trap 'rozi_cli sessions kill vt-qual' EXIT
rozi_session split --cwd "$PWD" --argv /bin/bash "$PWD/workload"
id=$(rozi_session list-panes --format json | jq -er '.data[0].id')
rozi_session capture-pane --target "$id" --wait-for VT-READY --timeout 15s
```

Run the following attachment in a private Sway display (1280×720 headless
output, pixman compositor). Set `lab` and `bin` to the same values.
To skip first-run onboarding, create empty files `shown/v0.4.0` and
`ran/v0.4.0` under `$lab/state/release-notes/` in this disposable lab.

```bash
TUI_LIPAN_DESKTOP_CAPTURE="$lab/frame.png" \
TUI_LIPAN_DESKTOP_CAPTURE_DELAY_MS=2000 TUI_LIPAN_DESKTOP_CAPTURE_EXIT=1 \
    "$bin/rozi-desktop" --runtime-dir "$lab" sessions attach vt-qual
```

After the window closes, continue in the original shell.

```bash
id=$(rozi_session list-panes --format json | jq -er '.data[0].id')
rozi_session send-keys --target "$id" ':801' Enter --wait-for '界-line-800' --timeout 12s --capture text
rozi_session send-keys --target "$id" ':q!' Enter --wait-for VT-RETURNED --timeout 12s --capture text
rozi_session capture-pane --target "$id" --scrollback 1500 --format text > history.txt
python3 - <<'PY'
actual = open("history.txt", encoding="utf-8").read().splitlines()
assert actual == [f"record-{i:04} 東京 e\u0301" for i in range(1, 1025)] + ["VT-RETURNED"]
PY
```
