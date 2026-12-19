//! Read a styled row after a split Unicode write and a cursor query.
use lipan_vt::{CellAttrs, Terminal};

fn main() {
    let mut vt = Terminal::new(2, 20, 32);
    let mut replies = Vec::new();
    for fragment in "\x1b[1m東京\x1b[m\x1b[6n".as_bytes().chunks(2) {
        vt.feed_with(fragment, |b| replies.extend_from_slice(b));
    }
    assert_eq!(replies, b"\x1b[1;5R");
    let row = vt.row(vt.history_size()).unwrap();
    for (column, cell) in row.cells().iter().enumerate() {
        let flags = cell.attributes();
        if flags.contains(CellAttrs::BOLD) && !flags.contains(CellAttrs::WIDE_CHAR_SPACER) {
            println!("{column} {}", cell.character());
        }
    }
}
