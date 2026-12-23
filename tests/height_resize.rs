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
            Some(points) => points[0].expect("the row is retained"),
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
