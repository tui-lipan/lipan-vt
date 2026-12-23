//! Following points through a resize only observes it. The text, the wraps and
//! the evictions are those of the same resize without any points.
use lipan_vt::integration::{
    AnchorKind, CellRead, CursorAnchor, EngineAnchor, EngineConfig, EngineCursorShape,
    EngineCursorStyle, EngineObserver, GridStep, NativeEngine, PromptAnchor, ResizeOutcome,
    ResizeRequest, TrackedPoint,
};

struct Quiet;
struct Never;
impl EngineAnchor for Never {
    fn kind(&self) -> AnchorKind {
        AnchorKind::Order
    }
}
impl EngineObserver for Quiet {
    type Anchor = Never;
    fn respond(&mut self, _: Vec<u8>) {}
    fn grid_step(&mut self, _: GridStep) {}
    fn osc(&mut self, _: &[&[u8]]) {}
    fn xtversion_query(&mut self) {}
    fn pointer_reset(&mut self) {}
    fn alternate_screen(&mut self, _: bool) {}
    fn take_anchor(&mut self) -> Option<Never> {
        None
    }
    fn anchor(&mut self, _: Never, _: Option<CursorAnchor>) {}
}

fn engine(rows: u16, cols: u16, scrollback: usize, input: &str) -> NativeEngine {
    let mut engine = NativeEngine::new(EngineConfig {
        rows,
        cols,
        scrollback,
        default_cursor_style: EngineCursorStyle {
            shape: EngineCursorShape::Block,
            blinking: true,
        },
    });
    engine.feed(input.as_bytes(), &mut Quiet);
    engine
}

fn point(absolute_line: usize, column: u16) -> TrackedPoint {
    TrackedPoint {
        absolute_line,
        column,
        alt_screen: false,
    }
}

fn resize(
    engine: &mut NativeEngine,
    (rows, cols): (u16, u16),
    prompt: Option<PromptAnchor>,
    track: Option<&[TrackedPoint]>,
) -> ResizeOutcome {
    engine.resize(ResizeRequest {
        rows,
        cols,
        prompt,
        track,
    })
}

fn text(engine: &NativeEngine) -> Vec<String> {
    (0..engine.history_size() + engine.screen_lines())
        .map(|y| {
            let row = engine.row(y);
            let text: String = row.cells().iter().map(|c| c.character()).collect();
            text.trim_end().to_owned()
        })
        .collect()
}

#[test]
fn a_point_after_the_text_does_not_add_a_row() {
    // The text fills three rows exactly. A fourth one would push out the first.
    let input = "x".repeat(18) + "\x1b[1;1H";
    // There is no cell left beside it, so the points are past the margin.
    for (column, landed) in [(18, 6), (19, 7)] {
        let mut engine = engine(3, 20, 0, &input);
        let out = resize(&mut engine, (3, 6), None, Some(&[point(0, column)]));
        assert_eq!(out.evicted, 0);
        assert_eq!(text(&engine), ["xxxxxx"; 3]);
        assert_eq!(out.relocated, Some(vec![Some((2, landed))]));
    }
}

#[test]
fn a_point_beside_the_text_keeps_its_place_on_the_line() {
    // Columns count on from the end of the text, past the right margin if need be.
    for (column, expected) in [(12, (1, 2)), (14, (1, 4)), (30, (1, 20))] {
        let mut engine = engine(4, 40, 10, "0123456789ab\r\nnext");
        let out = resize(&mut engine, (4, 10), None, Some(&[point(0, column)]));
        assert_eq!(out.relocated, Some(vec![Some(expected)]), "{column}");
        assert_eq!(text(&engine), ["0123456789", "ab", "next", "", ""]);
    }
}

#[test]
fn a_point_past_the_margin_returns_when_the_screen_widens() {
    // One point is right after the text and one further away. The wide
    // characters leave a blank at the margin of an odd width.
    for text in ["x".repeat(50), format!("a{}b", "漢".repeat(24))] {
        for widths in [
            &[25, 60][..],
            &[10, 7, 60],
            &[49, 25, 2, 33, 60],
            &[90, 25, 60],
        ] {
            let mut engine = engine(8, 60, 200, &format!("{text}\r\nnext"));
            let start = [point(0, 0), point(0, 49), point(0, 50), point(0, 55)];
            let mut points = start.to_vec();
            for &cols in widths {
                let out = resize(&mut engine, (8, cols), None, Some(&points));
                for (point, landed) in points.iter_mut().zip(out.relocated.into_iter().flatten()) {
                    let (line, column) = landed.expect("the row is not cut off");
                    point.absolute_line = usize::try_from(line).expect("history has room");
                    point.column = column;
                }
            }
            assert_eq!(points, start, "{widths:?}");
        }
    }
}

#[test]
fn a_point_past_the_margin_of_a_wrapped_row_stays_on_that_row() {
    // The line went on after the host noted the point, so it counts as the last cell.
    let mut engine = engine(4, 10, 10, &"0123456789".repeat(2));
    let points = [point(0, 10), point(0, 30)];
    let out = resize(&mut engine, (4, 20), None, Some(&points));
    assert_eq!(out.relocated, Some(vec![Some((0, 9)); 2]));
}

#[test]
fn points_on_blank_rows_do_not_hold_on_to_them() {
    // The wrapped line needs two of the blank rows below the cursor.
    let input = "x".repeat(30) + "\x1b[1;1H";
    let mut engine = engine(5, 30, 0, &input);
    let points = [point(1, 3), point(2, 25), point(3, 0), point(4, 0)];
    let out = resize(&mut engine, (5, 10), None, Some(&points));
    assert_eq!(out.evicted, 0);
    assert_eq!(
        text(&engine),
        ["xxxxxxxxxx", "xxxxxxxxxx", "xxxxxxxxxx", "", ""]
    );
    // The rows that are left follow the text. The others went off the bottom.
    let expected = vec![Some((3, 3)), Some((4, 25)), None, None];
    assert_eq!(out.relocated, Some(expected));
}

#[test]
fn points_on_rows_a_shorter_screen_cuts_off_are_gone() {
    let input = "x".repeat(35) + "\x1b[6;1Hbelow\x1b[1;1H\x1b[6;1H\x1b[K\x1b[1;1H";
    let mut engine = engine(8, 40, 0, &input);
    let points: Vec<_> = (0..8).map(|y| point(y, 0)).collect();
    let out = resize(&mut engine, (4, 20), None, Some(&points));
    assert_eq!(out.evicted, 0);
    assert_eq!(text(&engine), [&"x".repeat(20), &"x".repeat(15), "", ""]);
    let landed = out.relocated.expect("the line wraps");
    assert_eq!(landed[..3], [Some((0, 0)), Some((2, 0)), Some((3, 0))]);
    assert_eq!(landed[3..], [None; 5]);
}

#[test]
fn a_point_on_an_evicted_row_reports_how_far_above_it_is() {
    // Each line takes two rows at the new width, and four rows fit.
    let input = format!("{0}\r\n{0}\r\n{0}\r\nend", "x".repeat(20));
    let points = [point(0, 0), point(0, 12), point(1, 3), point(2, 15)];
    let mut engine = engine(4, 20, 0, &input);
    let out = resize(&mut engine, (4, 10), None, Some(&points));
    assert_eq!(out.evicted, 3);
    assert_eq!(
        out.relocated,
        Some(vec![
            Some((-3, 0)),
            Some((-2, 2)),
            Some((-1, 3)),
            Some((2, 5))
        ])
    );
}

#[test]
fn rows_a_lower_height_evicts_before_the_rewrap_count_as_they_were() {
    let input = format!("one\r\ntwo\r\n{}\r\nend", "x".repeat(20));
    let points = [point(0, 15), point(1, 1), point(2, 12)];
    let mut engine = engine(4, 20, 0, &input);
    let out = resize(&mut engine, (2, 10), None, Some(&points));
    // The lower height takes two rows, and the rewrap one more.
    assert_eq!(
        (out.evicted, text(&engine)),
        (3, vec!["x".repeat(10), "end".into()])
    );
    assert_eq!(
        out.relocated,
        Some(vec![Some((-3, 15)), Some((-2, 1)), Some((0, 2))])
    );
}

#[test]
fn a_resize_counts_an_eviction_the_host_has_not_seen() {
    // The emoji wraps and pushes out a row. A variation selector could still
    // undo that, so the host hears of it with the next input or resize.
    struct Evicted(usize);
    impl EngineObserver for Evicted {
        type Anchor = Never;
        fn respond(&mut self, _: Vec<u8>) {}
        fn grid_step(&mut self, step: GridStep) {
            self.0 += step.evicted;
        }
        fn osc(&mut self, _: &[&[u8]]) {}
        fn xtversion_query(&mut self) {}
        fn pointer_reset(&mut self) {}
        fn alternate_screen(&mut self, _: bool) {}
        fn take_anchor(&mut self) -> Option<Never> {
            None
        }
        fn anchor(&mut self, _: Never, _: Option<CursorAnchor>) {}
    }
    for (size, prompt) in [
        ((3, 2), None),
        ((3, 2), Some(2)),
        ((3, 6), None),
        ((2, 3), None),
    ] {
        let run = |commit: &str| {
            let mut engine = engine(3, 4, 0, "\x1b[?2027h");
            let mut host = Evicted(0);
            engine.feed(
                format!("aaaa\r\nbbbb\r\nccc⌚{commit}").as_bytes(),
                &mut host,
            );
            // The host counts lines from the oldest one it knows of.
            let line = |y: usize| y.wrapping_sub(host.0);
            let points: Vec<_> = (0..4).map(|y| point(line(y), 1)).collect();
            let prompt = prompt.map(|y| PromptAnchor {
                absolute_line: line(y),
                column: 1,
            });
            let out = resize(&mut engine, size, prompt, Some(&points));
            let prompt = out.prompt.map(|p| (p.absolute_line + host.0, p.column));
            let points = out.relocated.expect("a row rewraps");
            (host.0, host.0 + out.evicted, prompt, points, text(&engine))
        };
        let (held, committed) = (run(""), run("\x1b[4h\x1b[4l"));
        assert_eq!((held.0, committed.0), (0, 1));
        assert_eq!((held.1, held.2), (committed.1, committed.2), "{size:?}");
        assert_eq!(held.3[1..], committed.3[1..], "{size:?}");
        assert_eq!(held.4, committed.4, "{size:?}");
        // The held row is directly above the ones that the resize pushed out.
        assert_eq!(held.3[0], Some((-(held.1 as i64), 1)), "{size:?}");
    }
}

#[test]
fn a_prompt_inside_a_wide_character_erases_all_of_it() {
    let mut engine = engine(3, 10, 10, "ab漢 typed");
    let prompt = PromptAnchor {
        absolute_line: 0,
        column: 3,
    };
    resize(&mut engine, (3, 9), Some(prompt), None);
    assert_eq!(text(&engine), ["ab", "", ""]);
}

#[test]
fn a_prompt_at_the_margin_leaves_no_padding_behind() {
    // The wide character wraps and leaves a blank at the margin before it.
    for below in ["", "\r\nline2\r\nline3"] {
        let mut engine = engine(2, 10, 10, &format!("aaaaaaaaa漢{below}"));
        let prompt = PromptAnchor {
            absolute_line: 0,
            column: 10,
        };
        resize(&mut engine, (2, 12), Some(prompt), None);
        let plain = |cell: &lipan_vt::Cell| cell.attrs().bits() == 0;
        assert!(engine.row(0).cells().iter().all(plain));
        assert_eq!(text(&engine)[0], "aaaaaaaaa");
    }
}

#[test]
fn points_past_the_end_are_gone() {
    let mut engine = engine(4, 20, 0, &("x".repeat(20) + "\x1b[1;1H"));
    let points = [point(4, 0), point(usize::MAX, 0)];
    let out = resize(&mut engine, (4, 10), None, Some(&points));
    assert_eq!(out.relocated, Some(vec![None, None]));
}

/// A small deterministic generator, so a failing seed can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n
    }

    fn between(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }

    /// Text with wide characters, blanks, colors and cursor moves.
    fn input(&mut self, rows: usize, cols: usize) -> String {
        let mut input = String::new();
        for _ in 0..self.between(1, 14) {
            match self.below(10) {
                0..=2 => input += &"abcdefgh".repeat(5)[..self.between(1, 40)],
                3 => input += &"漢".repeat(self.between(1, 9)),
                4 => input += "👩🏽‍🚀e\u{301}",
                5 | 6 => input += "\r\n",
                7 => input += "x\x08\x1b[K",
                8 => input += "\x1b[44m\x1b[K\x1b[m",
                _ => {
                    let (y, x) = (self.between(1, rows), self.between(1, cols));
                    input += &format!("\x1b[{y};{x}H");
                }
            }
        }
        input
    }
}

/// Everything a resize decides on the primary screen, even while it is hidden.
fn state(engine: &mut NativeEngine) -> impl PartialEq + std::fmt::Debug + use<> {
    engine.with_primary_screen(|engine| {
        let rows: Vec<_> = (0..engine.history_size() + engine.screen_lines())
            .map(|y| {
                let row = engine.row(y);
                (row.cells().to_vec(), row.wrapped())
            })
            .collect();
        let cursor = engine.cursor();
        let view = (engine.history_size(), engine.display_offset());
        (rows, view, (cursor.line, cursor.column))
    })
}

#[test]
fn points_never_change_what_a_resize_keeps() {
    let mut landed = 0;
    for seed in 1..=6000u64 {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (rows, cols) = (random.between(1, 9), random.between(1, 24));
        let input = random.input(rows, cols);
        let scrollback = [0, 2, 40][random.below(3)];
        let build = || engine(rows as u16, cols as u16, scrollback, &input);
        let (mut plain, mut tracked) = (build(), build());
        if random.below(4) == 0 {
            for engine in [&mut plain, &mut tracked] {
                engine.feed(b"\x1b[?1049h", &mut Quiet);
            }
        } else if random.below(3) == 0 {
            let offset = random.below(plain.history_size() + 1);
            plain.scroll_display_to(offset);
            tracked.scroll_display_to(offset);
        }
        for step in 0..3 {
            let size = (random.between(1, 9) as u16, random.between(1, 24) as u16);
            // The prompt starts at or above the cursor, as a shell leaves it.
            let (total, cursor) = plain.with_primary_screen(|engine| {
                let history = engine.history_size();
                let cursor = history + engine.cursor().line as usize;
                (history + engine.screen_lines(), cursor)
            });
            let prompt = (random.below(4) == 0).then(|| PromptAnchor {
                absolute_line: cursor - random.below(cursor.min(2) + 1),
                column: random.below(plain.columns() + 2),
            });
            let points: Vec<_> = (0..random.between(1, 5))
                .map(|_| point(random.below(total + 3), random.below(40) as u16))
                .collect();
            let context = format!(
                "seed {seed}, step {step}: {rows}x{cols}, {scrollback} lines, {input:?} \
                 to {size:?}, {prompt:?}, {points:?}"
            );
            let without = resize(&mut plain, size, prompt, None);
            let with = resize(&mut tracked, size, prompt, Some(&points));
            assert_eq!(with.evicted, without.evicted, "{context}");
            assert_eq!(with.prompt, without.prompt, "{context}");
            assert_eq!(state(&mut tracked), state(&mut plain), "{context}");
            let end =
                plain.with_primary_screen(|engine| engine.history_size() + engine.screen_lines());
            for &(line, column) in with.relocated.iter().flatten().flatten() {
                let Ok(line) = usize::try_from(line) else {
                    continue;
                };
                // Only the end of a line can have a point past the margin.
                let wraps = plain.with_primary_screen(|e| line < end && e.row(line).wrapped());
                let past = column >= size.1;
                assert!(
                    line < end && !(past && wraps),
                    "{context}: {:?}",
                    with.relocated
                );
                landed += 1;
            }
        }
    }
    assert!(landed > 5000, "too few points survived: {landed}");
}

#[test]
fn an_evicted_point_lands_where_it_would_with_more_history() {
    let mut above = 0;
    for seed in 1..=6000u64 {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (rows, cols) = (random.between(1, 9), random.between(1, 24));
        let input = random.input(rows, cols);
        let build = |scrollback| engine(rows as u16, cols as u16, scrollback, &input);
        let mut ample = build(500);
        let total = ample.history_size() + rows;
        // Room for the text as it is, but not always for what a rewrap makes of it.
        let mut short = build(ample.history_size() + random.below(3));
        // A height that takes rows before the rewrap is a case of its own.
        let columns = random.between(1, 24);
        let low = if columns > cols { 1 } else { rows };
        let size = (random.between(low, 9) as u16, columns as u16);
        let points: Vec<_> = (0..5)
            .map(|_| point(random.below(total + 2), random.below(40) as u16))
            .collect();
        let context = format!("seed {seed}: {rows}x{cols}, {input:?} to {size:?}, {points:?}");
        let expected = resize(&mut ample, size, None, Some(&points));
        let out = resize(&mut short, size, None, Some(&points));
        assert_eq!(expected.evicted, 0, "{context}");
        let shifted = expected.relocated.map(|mut points| {
            for (line, _) in points.iter_mut().flatten() {
                *line -= out.evicted as i64;
            }
            points
        });
        assert_eq!(out.relocated, shifted, "{context}");
        let landed = out.relocated.iter().flatten().flatten();
        above += landed.filter(|(line, _)| *line < 0).count();
    }
    assert!(above > 500, "too few points were evicted: {above}");
}
