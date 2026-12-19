//! Synthetic development streams. Each record occupies one physical line.
//! Generate input in small batches to avoid counting the corpus as scrollback.
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use crate::canonical::{fnv1a_bytes, normalize_text};
use crate::metrics::MemorySample;
use crate::runner::VtEngine;
use crate::workloads::{
    DEFAULT_COLS, DEFAULT_ROWS, ROLLOVER_BATCH_LINES as BATCH, ROLLOVER_HISTORY as LIMIT,
    xorshift64,
};

const TOTAL: usize = LIMIT * 3;
const COMMON_TAIL: usize = 49_000;

// With controls=false the same generator provides the expected visible text.
fn record(case: &str, i: usize, controls: bool, out: &mut String) {
    match case {
        "timestamp" => {
            let ms = i * 137;
            write!(out, "2026-01-19T{:02}:{:02}:{:02}.{:03}Z INFO worker: processed request, waiting for next job",
                ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000).unwrap();
        }
        "compiler" => {
            let (yellow, reset) = if controls {
                ("\x1b[1;33m", "\x1b[0m")
            } else {
                ("", "")
            };
            write!(out, "crates/module_{}/src/task_{}.rs:{}:{}: {yellow}warning{reset}: unused variable: `item_{}`",
                i % 53, i / 53 % 211, i % 491 + 1, i % 79 + 1, i % 109).unwrap();
        }
        "markdown" => match i % 7 {
            0 => write!(out, "### Step {} — inspect the stream", i / 7 + 1).unwrap(),
            1 => out.push_str("The agent found **two changes** in `src/parser.rs`."),
            2 => out.push_str("- Keep Unicode text such as 東京 and café intact."),
            3 => out.push_str("- Check the decoded output with this example."),
            4 => out.push_str("```rust"),
            5 => write!(out, "assert_eq!(parse({i}), Ok({i}));").unwrap(),
            _ => out.push_str("```"),
        },
        "localized" => write!(
            out,
            "building package terminal-core [progress {:03}/997] waiting for background jobs",
            i % 998
        )
        .unwrap(),
        "unique" => {
            // Multiplication by an odd number permutes u64. The first 16
            // digits identify the row and the rest have no shared template.
            let mut rng = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            for _ in 0..5 {
                write!(out, "{rng:016x}").unwrap();
                xorshift64(&mut rng);
            }
        }
        _ => panic!("unknown history workload {case}"),
    }
}

fn verify(case: &str, text: &str, history: usize, page_granular: bool) -> u64 {
    let count = history + usize::from(DEFAULT_ROWS) - 1;
    if page_granular {
        assert!(
            count >= COMMON_TAIL && history <= LIMIT,
            "history={history}"
        );
    } else {
        assert_eq!(history, LIMIT);
    }
    let normalized = normalize_text(text);
    let lines: Vec<_> = normalized.lines().collect();
    assert_eq!(lines.len(), count);
    let mut expected = String::new();
    for (i, actual) in (TOTAL - count..TOTAL).zip(&lines) {
        expected.clear();
        record(case, i, false, &mut expected);
        assert_eq!(*actual, expected, "{case} row {i}");
    }
    fnv1a_bytes(lines[count - COMMON_TAIL..].join("\n").as_bytes())
}

pub(crate) fn run<E: VtEngine>(case: &str, schedule: &str) {
    // Fault both scratch buffers in before the baseline. The split pattern
    // is independent of the data and continues across batches.
    let mut buf = " ".repeat(128 * BATCH);
    let mut sizes = vec![1u16; 128 * BATCH];
    black_box((&buf, &sizes));
    let base = MemorySample::current();
    assert!(base.pss_kib > 0, "missing Linux memory counters");
    let mut engine = E::new(DEFAULT_ROWS, DEFAULT_COLS, LIMIT);
    let mut seed = 56_789_123;
    let mut elapsed = Duration::ZERO;
    let mut bytes = 0;
    let mut rollover = Duration::ZERO;
    let mut rollover_bytes = 0;
    for start in (0..TOTAL).step_by(BATCH) {
        buf.clear();
        for i in start..start + BATCH {
            record(case, i, true, &mut buf);
            buf.push_str("\r\n");
        }
        sizes.clear();
        let mut left = buf.len();
        while left > 0 {
            let size = match schedule {
                "64" => 64,
                "4096" => 4096,
                "variable63" => (xorshift64(&mut seed) % 63 + 1) as usize,
                _ => panic!("unknown schedule {schedule}"),
            }
            .min(left);
            sizes.push(size as u16);
            left -= size;
        }
        let mut rest = buf.as_bytes();
        let now = Instant::now();
        for &size in &sizes {
            let (part, tail) = rest.split_at(usize::from(size));
            engine.feed(black_box(part));
            rest = tail;
        }
        let duration = now.elapsed();
        elapsed += duration;
        bytes += buf.len();
        if start >= LIMIT {
            rollover += duration;
            rollover_bytes += buf.len();
        }
    }
    let active = MemorySample::current().delta_from(base);
    let history = engine.history_size();
    let cursor = engine.cursor();
    assert_eq!((cursor.row, cursor.col), (usize::from(DEFAULT_ROWS) - 1, 0));
    let digest = verify(
        case,
        &engine.extract_text(),
        history,
        E::PAGE_GRANULAR_HISTORY,
    );
    let rate = |n: usize, t: Duration| n as f64 / 1_048_576.0 / t.as_secs_f64();
    println!(
        "{}\t{case}\t{schedule}\t{bytes}\t{:.4}\t{:.4}\t{}\t{}\t{history}\t{digest:016x}",
        E::NAME,
        rate(bytes, elapsed),
        rate(rollover_bytes, rollover),
        active.pss_kib,
        active.rss_kib
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_fit_and_retain_their_distinct_edit_patterns() {
        let line = |case, i, controls| {
            let mut text = String::new();
            record(case, i, controls, &mut text);
            text
        };
        for case in ["timestamp", "compiler", "markdown", "localized", "unique"] {
            for i in (0..1000).chain(TOTAL - 1000..TOTAL) {
                let plain = line(case, i, false);
                let wire = line(case, i, true);
                assert!(wire.len() + 2 <= 128);
                assert!(!plain.is_empty() && !plain.contains(char::is_control));
                assert_eq!(plain, wire.replace("\x1b[1;33m", "").replace("\x1b[0m", ""));
                assert!(plain.len() < usize::from(DEFAULT_COLS));
            }
        }
        let diff = |case| {
            line(case, 101, false)
                .bytes()
                .zip(line(case, 102, false).bytes())
                .filter(|(a, b)| a != b)
                .count()
        };
        assert_eq!(diff("localized"), 1);
        assert!(diff("unique") > 60);
        assert!(line("timestamp", 0, false).starts_with("2026-01-19T00:00:00.000Z"));
        assert!(line("markdown", 2, false).contains("東京"));
    }
}
