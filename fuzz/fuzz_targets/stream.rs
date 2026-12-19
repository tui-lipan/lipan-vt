#![no_main]

use libfuzzer_sys::fuzz_target;
use lipan_vt::Terminal;

fuzz_target!(|bytes: &[u8]| {
    let mut whole = Terminal::new(4, 17, 8);
    let mut split = Terminal::new(4, 17, 8);
    let mut expected = Vec::new();
    let mut replies = Vec::new();
    whole.feed_with(bytes, |b| expected.extend_from_slice(b));
    for byte in bytes {
        split.feed_with(std::slice::from_ref(byte), |b| replies.extend_from_slice(b));
    }
    assert_eq!(whole.sync_pending(), split.sync_pending());
    whole.flush_sync(|b| expected.extend_from_slice(b));
    split.flush_sync(|b| replies.extend_from_slice(b));
    assert_eq!(expected, replies);
    assert_eq!(
        whole.drain_clipboard_events(),
        split.drain_clipboard_events()
    );
    assert_eq!(whole.title(), split.title());
    assert_eq!(whole.bell_count(), split.bell_count());
    for (rows, cols) in [(4, 17), (2, 1), (6, 24)] {
        whole.resize(rows, cols);
        split.resize(rows, cols);
        assert!(whole.history_size() <= 8);
        assert_eq!(whole.is_alternate_screen(), split.is_alternate_screen());
        assert_eq!(whole.cursor(), split.cursor());
        assert_eq!(whole.total_lines(), split.total_lines());
        assert_eq!(whole.text(), split.text());
        for i in 0..whole.total_lines() {
            let a = whole.row(i).unwrap();
            let b = split.row(i).unwrap();
            assert_eq!(a.wrapped(), b.wrapped());
            assert_eq!(a.cells().len(), usize::from(cols));
            assert_eq!(a.cells().len(), b.cells().len());
            for (left, right) in a.cells().iter().zip(b.cells()) {
                assert_eq!(left.character(), right.character());
                assert_eq!(left.combining(), right.combining());
                assert_eq!(left.attributes(), right.attributes());
                assert_eq!(left.foreground(), right.foreground());
                assert_eq!(left.background(), right.background());
                assert_eq!(left.underline(), right.underline());
                assert_eq!(left.link(), right.link());
            }
        }
    }
});
