use lipan_vt::{CellAttrs, Terminal};

#[test]
fn short_ascii_prefix_and_han_survive_splits_and_row_recycling() {
    // Prime the recycled row cache. A one-byte prefix may already occupy
    // a backing cell when the next fragment switches to deferred text.
    let bytes = "A一\u{9fff}\x1b[b\r\n東京\u{85}日\u{301}!\r\nZ".as_bytes();
    for cut in 0..=bytes.len() {
        let mut term = Terminal::new(1, 12, 2);
        term.set_grapheme_clustering(true);
        term.feed(b"old\r\n");
        term.feed(&bytes[..cut]);
        term.feed(&bytes[cut..]);
        assert_eq!(
            term.text(),
            "A一\u{9fff}\u{9fff}\n東京日\u{301}!\nZ",
            "cut {cut}"
        );
        let row = term.row(0).unwrap();
        for x in [1, 3, 5] {
            assert!(row.cells()[x].attributes().contains(CellAttrs::WIDE_CHAR));
            assert!(
                row.cells()[x + 1]
                    .attributes()
                    .contains(CellAttrs::WIDE_CHAR_SPACER)
            );
        }
        assert_eq!(term.row(1).unwrap().cells()[4].combining(), &['\u{301}']);
        assert_eq!(term.cursor().column, 1);
    }
}

#[test]
fn invalid_han_suffix_or_wrap_replays_ascii_prefix_once() {
    for chunk in 1..=16 {
        let mut term = Terminal::new(1, 6, 3);
        term.feed(b"\r\n");
        for part in b"id\xe6\x97\xa5\xe5\x80x\r\nabc\xe6\x97\xa5\xe6\x9c\xac".chunks(chunk) {
            term.feed(part);
        }
        assert_eq!(term.text(), "\nid日\u{fffd}x\nabc日\n本", "chunk {chunk}");
        assert!(term.row(2).unwrap().wrapped());
        assert_eq!(term.cursor().column, 2);
    }
}

#[test]
fn single_character_writes_preserve_repetition_and_unfinished_scalars() {
    let mut term = Terminal::new(1, 16, 0);
    for c in "ab一\u{9fff}".chars() {
        term.feed(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    term.feed(b"\x1b[b");
    term.feed(b"\xe6\x97x");
    assert_eq!(term.text(), "ab一\u{9fff}\u{9fff}\u{fffd}x");
    assert_eq!(term.cursor().column, 10);
}
