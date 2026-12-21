use lipan_vt::Terminal;

fn assert_same_rows(actual: &Terminal, expected: &Terminal) {
    assert_eq!(actual.history_size(), expected.history_size());
    assert_eq!(actual.cursor(), expected.cursor());
    assert_eq!(actual.text(), expected.text());
    for i in 0..actual.total_lines() {
        let a = actual.row(i).unwrap();
        let b = expected.row(i).unwrap();
        assert_eq!(a.wrapped(), b.wrapped(), "wrap on row {i}");
        assert_eq!(a.cells(), b.cells(), "cells on row {i}");
    }
}

#[test]
fn batched_scroll_preserves_history_across_eviction_and_reflow() {
    // Change only a few columns so successive rows can share a base.
    // The control in the middle must stop the printable CRLF scanner.
    let mut input = String::new();
    for i in 0..48 {
        input.push_str(&format!("job {i:03} running\r\n"));
        if i == 30 {
            input.push_str("edited\rOK\r\n");
        }
    }
    for limit in [1, 3, 5, 23] {
        let mut batch = Terminal::new(6, 20, limit);
        let mut single = Terminal::new(6, 20, limit);
        batch.feed(input.as_bytes());
        for byte in input.as_bytes().chunks(1) {
            single.feed(byte);
        }
        assert_same_rows(&batch, &single);

        // A scroll can cross the end of the history ring and encounter
        // a styled row, a wide pair or a row requiring space trimming.
        let tail = "東京01\r\n東京02\r\n\x1b[31mred01\x1b[m\r\n\x1b[31mred02\x1b[m\r\nend  \r\n";
        batch.feed(tail.as_bytes());
        single.feed(tail.as_bytes());
        batch.feed(b"\x1b[5S");
        for _ in 0..5 {
            single.feed(b"\x1b[S");
        }
        assert_same_rows(&batch, &single);
        batch.resize(6, 5);
        single.resize(6, 5);
        assert_same_rows(&batch, &single);
    }
}

#[test]
fn truecolor_batches_keep_compound_attributes_and_resets() {
    let mut input = String::new();
    for i in 0..40 {
        input.push_str(&format!(
            "\x1b[1m\x1b[38;2;{i};12;255m\x1b[48;2;0;{i};32m\x1b[58;2;99;100;{i}mcolor\x1b[0m \
             \x1b[38;2;001;2;003;4munderline\x1b[m\r\n"
        ));
    }
    let mut batch = Terminal::new(4, 20, 17);
    let mut single = Terminal::new(4, 20, 17);
    batch.feed(input.as_bytes());
    for byte in input.as_bytes().chunks(1) {
        single.feed(byte);
    }
    assert_same_rows(&batch, &single);
}
