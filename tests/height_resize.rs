//! What a height change keeps on each screen, and where both cursors land.
use lipan_vt::Terminal;
use lipan_vt::integration::{
    AnchorKind, CursorAnchor, EngineAnchor, EngineConfig, EngineCursorShape, EngineCursorStyle,
    EngineObserver, GridStep, NativeEngine, PromptAnchor, ResizeRequest, TrackedPoint,
};

fn numbered(count: usize) -> String {
    let lines: Vec<_> = (1..=count).map(|i| format!("line-{i}")).collect();
    lines.join("\r\n")
}

fn rows(range: std::ops::RangeInclusive<usize>) -> String {
    let lines: Vec<_> = range.map(|i| format!("line-{i}")).collect();
    lines.join("\n")
}

/// Run `check` on a terminal fed whole and one byte at a time.
fn each_feed(rows: u16, history: usize, input: &str, check: impl Fn(Terminal)) {
    for read in [input.len(), 1] {
        let mut term = Terminal::new(rows, 20, history);
        for bytes in input.as_bytes().chunks(read) {
            term.feed(bytes);
        }
        check(term);
    }
}

fn at(term: &Terminal) -> (usize, usize) {
    let cursor = term.cursor();
    (cursor.row, cursor.column)
}

#[test]
fn text_below_the_cursor_survives_a_shorter_primary_screen() {
    let input = numbered(10) + "\x1b[6;3H";
    each_feed(10, 100, &input, |mut term| {
        // A drag repeats the same steps. History must not grow with it.
        for _ in 0..5 {
            term.resize(6, 20);
            assert_eq!(term.history_size(), 4);
            assert_eq!(term.text(), rows(1..=10));
            assert_eq!(at(&term), (1, 2));
            term.resize(10, 20);
            assert_eq!(term.history_size(), 0);
            assert_eq!(term.text(), rows(1..=10));
            assert_eq!(at(&term), (5, 2));
        }
        // Output still lands on the line the program left the cursor on.
        term.resize(6, 20);
        term.feed(b"NE");
        assert_eq!(term.text(), rows(1..=10).replace("line-6", "liNE-6"));
    });
}

#[test]
fn rows_without_text_are_dropped_before_any_row_scrolls() {
    // Rows 5 to 8 hold only a background color, as `CSI J` leaves them.
    let input = numbered(4) + "\r\n\x1b[44m\x1b[J\x1b[m\x1b[2;1H";
    each_feed(8, 100, &input, |mut term| {
        term.resize(4, 20);
        assert_eq!(term.history_size(), 0);
        assert_eq!(term.text(), rows(1..=4));
        assert_eq!(at(&term), (1, 0));
        term.resize(3, 20);
        assert_eq!(term.history_size(), 1);
        assert_eq!(term.text(), rows(1..=4));
        assert_eq!(at(&term), (0, 0));
    });
}

#[test]
fn the_cursor_row_stays_on_screen_when_the_text_cannot_fit() {
    let input = numbered(10) + "\x1b[3;1H";
    each_feed(10, 100, &input, |mut term| {
        term.resize(4, 20);
        // Two rows can scroll. The four lowest have nowhere to go.
        assert_eq!(term.history_size(), 2);
        assert_eq!(term.text(), rows(1..=6));
        assert_eq!(at(&term), (0, 0));
        term.resize(10, 20);
        assert_eq!(term.text(), rows(1..=6) + "\n\n\n\n");
        assert_eq!(at(&term), (2, 0));
    });
}

#[test]
fn the_history_limit_evicts_the_oldest_rows() {
    let input = numbered(12) + "\x1b[6;1H";
    each_feed(10, 3, &input, |mut term| {
        assert_eq!(term.history_size(), 2);
        term.resize(6, 20);
        assert_eq!(term.history_size(), 3);
        assert_eq!(term.text(), rows(4..=12));
        assert_eq!(at(&term), (1, 0));
    });
}

#[test]
fn the_alternate_screen_is_cropped_without_touching_the_hidden_primary() {
    let shell = numbered(8) + "\x1b[5;4H";
    let full_screen = "\x1b[?1049h\x1b[H".to_owned() + &numbered(10).replace("line", "edit");
    let edit = |range| rows(range).replace("line", "edit");
    // The cursor in the middle loses the rows at the bottom.
    each_feed(
        10,
        100,
        &format!("{shell}{full_screen}\x1b[4;1H"),
        |mut term| {
            term.resize(6, 20);
            assert_eq!((term.text(), at(&term)), (edit(1..=6), (3, 0)));
            term.resize(10, 20);
            assert_eq!(term.text(), edit(1..=6) + "\n\n\n\n");
            assert_eq!(term.history_size(), 0);
            term.feed(b"\x1b[?1049l");
            assert_eq!(term.text(), rows(1..=8) + "\n\n");
            assert_eq!(at(&term), (4, 3));
        },
    );
    // The cursor at the bottom stays on its row, so the top rows go instead.
    each_feed(10, 100, &format!("{shell}{full_screen}"), |mut term| {
        term.resize(6, 20);
        assert_eq!((term.text(), at(&term)), (edit(5..=10), (5, 7)));
        term.feed(b"\x1b[?1049l");
        assert_eq!(term.history_size(), 2);
        assert_eq!(term.text(), rows(1..=8));
        assert_eq!(at(&term), (2, 3));
    });
}

#[test]
fn a_saved_cursor_stays_on_its_text() {
    // An inline menu saves its origin once and redraws from there.
    let menu = "\x1b8\x1b[J1\r\n2\r\n3\r\n4\x1b8";
    let input = numbered(6) + "\r\n\n\n\n\x1b[3A\x1b7" + menu;
    each_feed(10, 100, &input, |mut term| {
        let expected = rows(1..=6) + "\n1\n2\n3\n4";
        assert_eq!((term.text(), at(&term)), (expected.clone(), (6, 0)));
        for height in [7, 10, 5, 10] {
            term.resize(height, 20);
            term.feed(menu.as_bytes());
            assert_eq!(term.text(), expected, "{height} rows");
            assert_eq!(at(&term).0 + term.history_size(), 6);
        }
    });
    // Text that went into history comes back under the saved cursor.
    each_feed(10, 100, "top\x1b7\x1b[10;1Hend", |mut term| {
        term.resize(4, 20);
        term.resize(10, 20);
        term.feed(b"\x1b8!");
        assert!(term.text().starts_with("top!\n"));
    });
    // Without a DECSC, DECRC still goes home.
    each_feed(4, 100, &numbered(8), |mut term| {
        term.resize(6, 20);
        term.feed(b"\x1b8");
        assert_eq!(at(&term), (0, 0));
    });
}

#[test]
fn a_saved_cursor_forgets_rows_that_left_history() {
    // The saved row scrolls off a short history while the screen is small.
    let mut evicted = Terminal::new(10, 20, 2);
    evicted.feed(format!("top\x1b7\r\n{}", numbered(9)).as_bytes());
    evicted.resize(4, 20);
    evicted.resize(6, 20);
    // The same rows disappear when a program erases the scrollback.
    let mut erased = Terminal::new(10, 20, 100);
    erased.feed(format!("top\x1b7\r\n{}", numbered(9)).as_bytes());
    erased.resize(6, 20);
    erased.feed(b"\x1b[3J");
    for mut term in [evicted, erased] {
        assert_eq!(term.history_size(), 0);
        // The position is now the top row. Rows pulled back above it push it down.
        let top = term.text().lines().next().unwrap().to_owned();
        term.feed(b"\x1b[6;1H\r\nnew-1\r\nnew-2\x1b[H");
        assert_eq!(term.history_size(), 2);
        term.resize(8, 20);
        assert!(term.text().starts_with(&top));
        term.feed(b"\x1b8");
        assert_eq!(at(&term).0, 2);
    }
}

#[test]
fn a_combining_mark_on_a_space_counts_as_text() {
    let input = numbered(3) + "\r\n \u{301}\x1b[2;1H";
    each_feed(4, 100, &input, |mut term| {
        term.resize(3, 20);
        assert_eq!(term.history_size(), 1);
        assert_eq!(term.text(), rows(1..=3) + "\n \u{301}");
    });
}

#[test]
fn an_inline_picker_redraws_over_itself_after_a_resize() {
    // The movements fzf --height --layout=reverse makes. The cursor rests on
    // the query above the list and every move is relative to it.
    let draw = "\r\x1b[J> \r\n1\r\n2\r\n3\r\n4\r\n5\x1b[5A\r\x1b[2C";
    let redraw = "\x1b[5B\x1b[5A".to_owned() + draw;
    let input = numbered(5) + "\r\n$ pick\r\n" + draw;
    each_feed(16, 100, &input, |mut term| {
        let expected = rows(1..=5) + "\n$ pick\n>\n1\n2\n3\n4\n5";
        let text = |term: &Terminal| {
            let text = term.text();
            text.trim_end().to_owned()
        };
        assert_eq!(text(&term), expected);
        for height in [9, 16, 7, 16] {
            term.resize(height, 20);
            term.feed(redraw.as_bytes());
            assert_eq!(text(&term), expected, "{height} rows");
        }
        // Closing the picker leaves every earlier line in place.
        term.feed(b"\r\x1b[J$ ");
        assert_eq!(text(&term), rows(1..=5) + "\n$ pick\n$");
    });
}

#[test]
fn height_and_width_can_change_together() {
    let input = numbered(9) + "\r\nabcdefgh\x1b[6;3H";
    each_feed(10, 100, &input, |mut term| {
        term.resize(6, 7);
        assert_eq!(term.text(), rows(1..=9) + "\nabcdefg\nh");
        assert_eq!(at(&term).0 + term.history_size(), 5);
        term.resize(10, 20);
        assert_eq!(term.text(), rows(1..=9) + "\nabcdefgh");
        assert_eq!(at(&term), (5, 2));
    });
}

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

fn engine(input: &str, scrollback: usize) -> NativeEngine {
    let mut engine = NativeEngine::new(EngineConfig {
        rows: 10,
        cols: 20,
        scrollback,
        default_cursor_style: EngineCursorStyle {
            shape: EngineCursorShape::Block,
            blinking: true,
        },
    });
    engine.feed(input.as_bytes(), &mut Quiet);
    engine
}

#[test]
fn hosts_can_follow_points_and_evictions() {
    // The point is on line-9, below the cursor on line-6.
    let point = TrackedPoint {
        absolute_line: 8,
        column: 5,
        alt_screen: false,
    };
    for (cols, scrollback, evicted) in [(20, 100, 0), (6, 100, 0), (20, 1, 3)] {
        let mut engine = engine(&(numbered(10) + "\x1b[6;1H"), scrollback);
        let out = engine.resize(ResizeRequest {
            rows: 6,
            cols,
            prompt: None,
            track: Some(&[point]),
        });
        assert_eq!(out.evicted, evicted);
        // Line indices still hold after a height change, less the evictions.
        let (line, column) = match out.relocated {
            Some(points) => {
                let (line, column) = points[0].expect("the row is not cut off");
                (usize::try_from(line).expect("the row is retained"), column)
            }
            None => (point.absolute_line - evicted, point.column),
        };
        let row = engine.row(line);
        assert_eq!(row.cells()[usize::from(column)].character(), '9');
    }
}

#[test]
fn a_cleared_prompt_leaves_nothing_to_scroll() {
    // The host erases the prompt and all input below it for the shell to
    // redraw, so those rows are blank and the prompt keeps its position.
    let input = numbered(4) + "\r\n$ for\r\n> a\r\n> b\r\n> done\x1b[5;3H";
    let mut engine = engine(&input, 100);
    let prompt = PromptAnchor {
        absolute_line: 4,
        column: 0,
    };
    let out = engine.resize(ResizeRequest {
        rows: 6,
        cols: 20,
        prompt: Some(prompt),
        track: None,
    });
    assert_eq!((out.evicted, out.prompt), (0, Some(prompt)));
    assert_eq!((engine.history_size(), engine.cursor().line), (0, 4));
}

/// A 60-column line that wraps over six rows of ten, below the cursor's row.
const LONG: &str = "0123456789abcdefghij0123456789ABCDEFGHIJ0123456789klmnopqrst";

#[test]
fn a_shorter_and_wider_screen_joins_wrapped_rows_before_dropping_any() {
    let input = format!("line-1\r\nline-2\r\n{LONG}\x1b[2;3H");
    for read in [input.len(), 1] {
        let mut term = Terminal::new(8, 10, 100);
        for bytes in input.as_bytes().chunks(read) {
            term.feed(bytes);
        }
        term.resize(4, 30);
        let (a, b) = LONG.split_at(30);
        assert_eq!(term.text(), format!("line-1\nline-2\n{a}\n{b}"));
        assert_eq!((term.history_size(), at(&term)), (0, (1, 2)));
        // One row fewer than the text needs: the top row scrolls.
        term.resize(8, 10);
        term.resize(3, 30);
        assert_eq!(term.text(), format!("line-1\nline-2\n{a}\n{b}"));
        assert_eq!((term.history_size(), at(&term)), (1, (0, 2)));
        term.resize(8, 10);
        assert_eq!(term.text().replace('\n', ""), format!("line-1line-2{LONG}"));
    }
}

#[test]
fn a_shorter_and_wider_resize_matches_widening_first() {
    // Wrapped rows sit above and below the cursor, in history and on screen.
    let lines = [LONG, "short", "", "界界界界界界界", LONG, "end"];
    for cursor in 1..=8 {
        for (rows, cols) in [(1, 11), (3, 13), (5, 25), (7, 80)] {
            for limit in [0, 3, 100] {
                let mut both = Terminal::new(8, 10, limit);
                let input = format!("{}\x1b[{cursor};4H", lines.join("\r\n"));
                both.feed(input.as_bytes());
                let mut steps = Terminal::new(8, 10, limit);
                steps.feed(input.as_bytes());
                both.resize(rows, cols);
                steps.resize(8, cols);
                steps.resize(rows, cols);
                let case = format!("cursor {cursor} to {rows}x{cols} limit {limit}");
                assert_eq!(both.text(), steps.text(), "{case}");
                assert_eq!(at(&both), at(&steps), "{case}");
                assert_eq!(both.history_size(), steps.history_size(), "{case}");
            }
        }
    }
}

#[test]
fn a_shorter_and_wider_alternate_screen_is_still_cropped() {
    let mut term = Terminal::new(8, 10, 100);
    term.feed(format!("\x1b[?1049h\x1b[Hline-1\r\nline-2\r\n{LONG}\x1b[2;1H").as_bytes());
    term.resize(4, 30);
    assert_eq!(term.text(), "line-1\nline-2\n0123456789\nabcdefghij");
}

#[test]
fn hosts_can_follow_points_and_prompts_through_a_shorter_wider_resize() {
    // History holds the long line. The points are on its last character and
    // on "tail", and the prompt is below them.
    let input = format!("{LONG}\r\ntail\r\n\r\n\r\n\r\n\r\n\r\n$ typed");
    let point = |absolute_line, column| TrackedPoint {
        absolute_line,
        column,
        alt_screen: false,
    };
    for scrollback in [100, 6, 1] {
        let mut engine = NativeEngine::new(EngineConfig {
            rows: 8,
            cols: 10,
            scrollback,
            default_cursor_style: EngineCursorStyle {
                shape: EngineCursorShape::Block,
                blinking: true,
            },
        });
        engine.feed(input.as_bytes(), &mut Quiet);
        let total = engine.history_size() + 8;
        let gone = 13 - total;
        let tail = 6 - gone;
        let prompt = PromptAnchor {
            absolute_line: 12 - gone,
            column: 0,
        };
        let out = engine.resize(ResizeRequest {
            rows: 4,
            cols: 30,
            prompt: Some(prompt),
            track: Some(&[point(tail - 1, 9), point(tail, 0)]),
        });
        let relocated = out.relocated.expect("rows were joined");
        for (point, expected) in relocated.iter().zip(['t', 't']) {
            // A point may be evicted, but never left on other text.
            let (line, column) = point.expect("the row is not cut off");
            if let Ok(line) = usize::try_from(line) {
                let row = engine.row(line);
                assert_eq!(row.cells()[usize::from(column)].character(), expected);
            }
        }
        if scrollback == 100 {
            assert!(relocated.iter().flatten().all(|&(line, _)| line >= 0));
        }
        // The anchor counts evicted rows. The cursor waits on the prompt's row.
        let anchor = out.prompt.expect("the prompt is retained");
        let cursor = engine.history_size() + engine.cursor().line as usize;
        assert_eq!(anchor.absolute_line - out.evicted, cursor, "{scrollback}");
        assert!(
            engine
                .row(cursor)
                .cells()
                .iter()
                .all(|c| c.character() == ' ')
        );
    }
}

#[test]
fn a_scrolled_back_view_stays_on_its_text_when_the_screen_gets_shorter_and_wider() {
    // Lines of 20 columns wrap over two rows of ten. Short ones do not wrap.
    for (tail, count) in [("4567890123456789", 14), ("4567890123456789", 6), ("", 30)] {
        for scrollback in [100, 6] {
            for wanted in 1..=20 {
                for tracked in [None, Some(&[][..])] {
                    let mut engine = NativeEngine::new(EngineConfig {
                        rows: 8,
                        cols: 10,
                        scrollback,
                        default_cursor_style: EngineCursorStyle {
                            shape: EngineCursorShape::Block,
                            blinking: true,
                        },
                    });
                    let lines: Vec<_> = (10..10 + count).map(|i| format!("L{i}_{tail}")).collect();
                    engine.feed(lines.join("\r\n").as_bytes(), &mut Quiet);
                    engine.scroll_display_to(wanted);
                    let offset = engine.display_offset();
                    let text = |engine: &NativeEngine, y: usize| -> String {
                        let row = engine.row(y);
                        row.cells().iter().map(|c| c.character()).collect()
                    };
                    // The label of the line at the top of the view, which can
                    // start on the row above it.
                    let top = engine.history_size() - offset;
                    let label = [top, top.saturating_sub(1)]
                        .map(|y| text(&engine, y))
                        .into_iter()
                        .find(|row| row.starts_with('L'))
                        .map(|row| row[..3].to_string());
                    let out = engine.resize(ResizeRequest {
                        rows: 4,
                        cols: 30,
                        prompt: None,
                        track: tracked,
                    });
                    let history = engine.history_size();
                    let y = label
                        .and_then(|l| (0..history + 4).find(|&y| text(&engine, y).starts_with(&l)))
                        // Its row was evicted, so the oldest one takes its place.
                        .unwrap_or(0);
                    let case = format!("{count} lines, limit {scrollback}, offset {offset}");
                    assert_eq!(engine.display_offset(), history.saturating_sub(y), "{case}");
                    if tracked.is_none() {
                        assert!(out.relocated.is_none(), "{case}");
                    } else if let Some(points) = out.relocated {
                        assert!(points.is_empty(), "{case}");
                    }
                }
            }
        }
    }
}

#[test]
fn scrolling_back_does_not_change_what_a_shorter_and_wider_resize_keeps() {
    let prompt = |absolute_line| {
        Some(PromptAnchor {
            absolute_line,
            column: 0,
        })
    };
    // Each input leaves an empty row that continues a wrapped one, either
    // erased by the program or cleared with the prompt.
    let cases = [
        (
            "0123456789abcdefghijx\x08\x1b[K\r\nL3\r\nL4\r\nL5\r\nL6",
            None,
        ),
        (
            "0123456789abcdefghij$ prompt\r\n> c1\r\n> c2\r\n> c3\r\n> c4",
            prompt(2),
        ),
    ];
    for (input, prompt) in cases {
        for scrollback in [10, 3] {
            let resized = |offset| {
                let mut engine = NativeEngine::new(EngineConfig {
                    rows: 4,
                    cols: 10,
                    scrollback,
                    default_cursor_style: EngineCursorStyle {
                        shape: EngineCursorShape::Block,
                        blinking: true,
                    },
                });
                engine.feed(input.as_bytes(), &mut Quiet);
                engine.scroll_display_to(offset);
                let points = [(3, 0), (5, 1)].map(|(absolute_line, column)| TrackedPoint {
                    absolute_line,
                    column,
                    alt_screen: false,
                });
                let out = engine.resize(ResizeRequest {
                    rows: 2,
                    cols: 20,
                    prompt,
                    track: Some(&points),
                });
                let rows: Vec<_> = (0..engine.history_size() + 2)
                    .map(|y| {
                        let row = engine.row(y);
                        let text: String = row.cells().iter().map(|c| c.character()).collect();
                        (text, row.wrapped())
                    })
                    .collect();
                let anchor = out.prompt.map(|p| (p.absolute_line, p.column));
                (rows, out.evicted, anchor, out.relocated)
            };
            let live = resized(0);
            for offset in 1..=scrollback {
                assert_eq!(resized(offset), live, "offset {offset}, limit {scrollback}");
            }
        }
    }
}
