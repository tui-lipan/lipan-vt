# Idle history memory

At [7171399](https://github.com/tui-lipan/lipan-vt/tree/7171399), trimming
allocations saved **zero measured PSS** on both 50,000-row workloads.
ASCII rows were already patches. Styled records had 2.4 MB of spare capacity.
Shrinking them took a median 1.851 ms and left the resident pages allocated.
We rejected the extra pass.

The existing history snapshot encoded the same ASCII and styled grids in
1,010,129 and 6,551,047 bytes. Decoding and prepending the full history took
median times of 4.256 and 30.589 ms, respectively. Every restored cell and
wrap flag matched. An offline zstd level 1 probe reduced the files to
23,357 and 125,489 bytes. Those are file sizes. A live engine would also need
a row index, dictionary state, working buffers and a strategy for random reads.
A synchronous whole-history restore would put the measured cost on the first
reader. Test bounded pages and cold-scroll latency before adopting compression.

## Reproduce

On Linux in a disposable checkout of 7171399, apply the
[instrumentation](idle.patch). Use the same 350,000-line fills as the
memory benchmark. Each of three repetitions uses fresh processes.

```sh
git apply /path/to/idle.patch
for trial in 1 2 3; do
  for case in mem-ascii-50k mem-styled-50k; do
    cargo run --locked --release --example idle_probe -- "$case"
  done
done
for file in mem-*.bin; do zstd -1 -c "$file" | wc -c; done
```

[Raw observations](idle.txt) list the case, counts of full, packed and patch
rows, PSS before and after in KiB, spare bytes, shrink time in µs, codec,
encoded bytes, encode time and decode plus prepend time in µs. The last two
lines contain compressed sizes in bytes.
