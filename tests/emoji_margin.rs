use lipan_vt::{Cell, CellAttrs, Terminal};

type Glyphs = &'static [(&'static str, usize)];

// Row 3 of tui-lipan/rozi#600, by the columns each glyph occupies.
// Scalars advance on their own unless DEC mode 2027 joins them.
const LEGACY: Glyphs = &[
    ("0003 emoji ", 11),
    ("🦀", 2),
    (" ", 1),
    ("🚀", 2),
    (" family ", 8),
    ("👩\u{200d}", 2),
    ("👩\u{200d}", 2),
    ("👧", 2),
    (" flag ", 6),
    ("🇵", 1),
    ("🇱", 1),
    (" heart ", 7),
    ("❤\u{fe0f}", 1),
];
const CLUSTERED: Glyphs = &[
    ("0003 emoji ", 11),
    ("🦀", 2),
    (" ", 1),
    ("🚀", 2),
    (" family ", 8),
    ("👩\u{200d}👩\u{200d}👧", 2),
    (" flag ", 6),
    ("🇵🇱", 2),
    (" heart ", 7),
    ("❤\u{fe0f}", 2),
];
const MODES: [(bool, Glyphs, usize); 2] = [(false, LEGACY, 46), (true, CLUSTERED, 43)];

const WIDE: CellAttrs = CellAttrs::WIDE_CHAR;
const TAIL: CellAttrs = CellAttrs::WIDE_CHAR_SPACER;
const PADDING: CellAttrs = CellAttrs::LEADING_WIDE_CHAR_SPACER;

type Expected = (String, CellAttrs);

// Lay the row out by hand: a glyph that does not fit starts the next row,
// and a column it could not use becomes padding.
fn layout(glyphs: Glyphs, cols: usize) -> Vec<Vec<Expected>> {
    let mut rows: Vec<Vec<Expected>> = vec![Vec::new()];
    let mut put = |text: &str, width: usize| {
        if rows.last().unwrap().len() + width > cols {
            if rows.last().unwrap().len() < cols {
                rows.last_mut().unwrap().push((" ".into(), PADDING));
            }
            rows.push(Vec::new());
        }
        let row = rows.last_mut().unwrap();
        if width == 2 {
            row.push((text.into(), WIDE));
            row.push((" ".into(), TAIL));
        } else {
            row.push((text.into(), CellAttrs::empty()));
        }
    };
    for &(text, width) in glyphs {
        if text.is_ascii() {
            assert_eq!(text.len(), width);
            for c in text.chars() {
                put(c.encode_utf8(&mut [0; 4]), 1);
            }
        } else {
            put(text, width);
        }
    }
    rows
}

fn source(glyphs: Glyphs) -> String {
    glyphs.iter().map(|&(text, _)| text).collect()
}

// The text to copy: one line per row, without spacers or padding.
fn copied(rows: &[Vec<Expected>]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            row.iter()
                .filter(|(_, attrs)| !attrs.intersects(CellAttrs::SPACERS))
                .map(|(text, _)| text.as_str())
                .collect()
        })
        .collect();
    lines.join("\n")
}

fn observed(cell: &Cell) -> Expected {
    let text = std::iter::once(cell.character()).chain(cell.combining().iter().copied());
    (text.collect(), cell.attributes())
}

fn check_rows(term: &Terminal, first: usize, expected: &[Vec<Expected>], case: &str) {
    for (y, want) in expected.iter().enumerate() {
        let row = term.row(first + y).unwrap();
        let mut got: Vec<_> = row.cells().iter().map(observed).collect();
        assert!(
            got.drain(want.len()..)
                .all(|cell| cell == (" ".into(), CellAttrs::empty())),
            "{case} row {y}"
        );
        assert_eq!(&got, want, "{case} row {y}");
        assert_eq!(row.wrapped(), y + 1 < expected.len(), "{case} row {y}");
    }
}

// The reported cursor is the physical column. `Terminal::cursor` moves
// to the start of a wide glyph.
fn check_cursor(term: &mut Terminal, expected: &[Vec<Expected>], cols: usize, case: &str) {
    let (y, end) = (expected.len() - 1, expected.last().unwrap().len());
    let mut reply = Vec::new();
    term.feed_with(b"\x1b[6n", |bytes| reply.extend_from_slice(bytes));
    assert_eq!(
        String::from_utf8(reply).unwrap(),
        format!(
            "\x1b[{};{}R",
            y - term.history_size() + 1,
            end.min(cols - 1) + 1
        ),
        "{case}"
    );
    let shown = match expected.last().unwrap().last().unwrap().1 {
        TAIL if end == cols => cols - 2,
        _ => end.min(cols - 1),
    };
    let cursor = term.cursor();
    assert_eq!(
        (cursor.row + term.history_size(), cursor.column),
        (y, shown),
        "{case}"
    );
    // A full row defers the wrap until the next character.
    term.feed(b"!");
    let (y, x) = if end == cols { (y + 1, 0) } else { (y, end) };
    let row = term.row(y).unwrap();
    assert_eq!(row.cells()[x].character(), '!', "{case}");
}

#[test]
fn joined_emoji_row_has_the_intended_width_at_45_columns() {
    for (clustered, second_row, columns) in [
        // 🦀 11, 🚀 14, 👩 24, 👩 26, 👧 28, 🇵 36, 🇱 37. The space after
        // "heart" fills column 44, so the narrow heart starts a row.
        (false, "❤\u{fe0f}", (1, 1)),
        // 🦀 11, 🚀 14, family 24, flag 32, heart 41 and 42.
        (true, "", (0, 43)),
    ] {
        let mut term = Terminal::new(2, 45, 0);
        term.set_grapheme_clustering(clustered);
        term.feed("0003 emoji 🦀 🚀 family 👩‍👩‍👧 flag 🇵🇱 heart ❤️".as_bytes());
        let text = term.text();
        let (first, second) = text.split_once('\n').unwrap();
        assert_eq!(second, second_row);
        assert_eq!(
            format!("{first}{second}"),
            "0003 emoji 🦀 🚀 family 👩‍👩‍👧 flag 🇵🇱 heart ❤️"
        );
        assert_eq!(term.row(0).unwrap().wrapped(), !clustered);
        let cursor = term.cursor();
        assert_eq!((cursor.row, cursor.column), columns);
    }
}

#[test]
fn joined_emoji_wrap_whole_at_every_margin_and_split() {
    for (clustered, glyphs, width) in MODES {
        assert_eq!(glyphs.iter().map(|g| g.1).sum::<usize>(), width);
        let input = source(glyphs);
        let bytes = input.as_bytes();
        for cols in 2..=50 {
            let expected = layout(glyphs, cols);
            let feed = |parts: &[&[u8]], case: &str| {
                let mut term = Terminal::new(30, cols as u16, 0);
                term.set_grapheme_clustering(clustered);
                for part in parts {
                    term.feed(part);
                }
                check_rows(&term, 0, &expected, case);
                assert_eq!(
                    term.text().trim_end_matches('\n'),
                    copied(&expected),
                    "{case}"
                );
                check_cursor(&mut term, &expected, cols, case);
            };
            let single: Vec<_> = bytes.chunks(1).collect();
            feed(&single, &format!("2027 {clustered} cols {cols} bytewise"));
            for cut in 0..=bytes.len() {
                let (a, b) = bytes.split_at(cut);
                feed(&[a, b], &format!("2027 {clustered} cols {cols} cut {cut}"));
            }
        }
    }
}

#[test]
fn joined_emoji_reflow_matches_direct_printing() {
    for (clustered, glyphs, _) in MODES {
        let input = source(glyphs);
        let wide = layout(glyphs, 72);
        for cols in 2..=50 {
            let case = format!("2027 {clustered} cols {cols}");
            let narrow = layout(glyphs, cols);
            // Three live rows push the reflowed row through history too.
            for rows in [3, 40] {
                let mut term = Terminal::new(rows, 72, 100);
                term.set_grapheme_clustering(clustered);
                term.feed(format!("a\r\n{input}\r\nz").as_bytes());
                for _ in 0..2 {
                    term.resize(rows, cols as u16);
                    check_rows(&term, 1, &narrow, &case);
                    let text = format!("a\n{}\nz", copied(&narrow));
                    assert_eq!(term.text().trim_end_matches('\n'), text, "{case}");
                    let last = term.row(1 + narrow.len()).unwrap();
                    assert_eq!(last.cells()[0].character(), 'z', "{case}");
                    term.resize(rows, 72);
                    check_rows(&term, 1, &wide, &case);
                    assert_eq!(term.text().trim_end(), format!("a\n{input}\nz"));
                }
            }
            // The cursor stays just past the heart, narrowed and widened again.
            for rows in [3, 30] {
                for (back, expected, width) in [(false, &narrow, cols), (true, &wide, 72)] {
                    let mut term = Terminal::new(rows, 72, 100);
                    term.set_grapheme_clustering(clustered);
                    term.feed(input.as_bytes());
                    term.resize(rows, cols as u16);
                    if back {
                        term.resize(rows, 72);
                    }
                    let case = format!("{case} rows {rows} back {back}");
                    check_cursor(&mut term, expected, width, &case);
                }
            }
        }
    }
}

#[test]
fn a_lone_regional_indicator_is_wide_only_when_clustered() {
    for (mode, width) in [("\x1b[?2027l", 1), ("\x1b[?2027h", 2)] {
        let mut term = Terminal::new(1, 8, 0);
        term.feed(format!("{mode}🇵").as_bytes());
        assert_eq!(term.cursor().column, width);
        assert_eq!(term.text(), "🇵");
    }
}
