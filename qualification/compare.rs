use std::fs;

struct Random(u64);

impl Random {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as usize % bound
    }

    fn stream(&mut self) -> Vec<u8> {
        const TOKENS: &[&[u8]] = &[
            b"plain",
            b"0123456789abcdef",
            b"\r\n",
            b"\x08",
            b"\x07",
            b"\t",
            b"\x1b7",
            b"\x1b8",
            "界面".as_bytes(),
            "a\u{301}👩‍💻🇵🇱".as_bytes(),
            "\u{10eeee}\u{305}".as_bytes(),
            b"\x1b[?2027h",
            b"\x1b[?2026h",
            b"\x1b[?2026l",
            b"\x1b[?1049h",
            b"\x1b[?1049l",
            b"\x1b[6n",
            b"\x1b[c",
            b"\x1b[18t",
            b"\x1b[?u",
            b"\x1b[?2026$p",
            b"\x1bP$qm\x1b\\",
            b"\x1b[4:3;38:2::3:4:5m",
            b"\x1b[m",
            b"\x1b[1;31m",
            b"\x1b[3;4H",
            b"\x1b[2;4r",
            b"\x1b[K",
            b"\x1b[2J",
            b"\x1b[3P",
            b"\x1b[2@",
            b"\x1b(0qx\x1b(B",
            b"\x1b[>1u",
            b"\x1b]8;id=a;https://example.org\x1b\\",
            b"\x1b]8;;\x1b\\",
            b"\x1b]52;c;dGVzdA==\x07",
            b"\x1b]0;title\x07",
            b"\x1b]10;?\x1b\\",
            b"\x1b_Ga=q,i=31;AAAA\x1b\\",
            b"\x1b]2;cancel\x18",
            b"\x1bPignored\x1a",
            b"\x1b[123;\x18",
            b"\x1b[99999999999C",
            b"\x1b[",
            b"\x1b",
            b"\x7f",
            b"\xff\xc0\xfe",
            b"\xe2\x82",
            b"\xf0\x80\x80\x80",
            b"\x9b",
        ];
        let mut bytes = Vec::new();
        for _ in 0..96 {
            if self.next(10) == 0 {
                bytes.push(self.next(256) as u8);
            } else {
                bytes.extend_from_slice(TOKENS[self.next(TOKENS.len())]);
            }
        }
        bytes
    }
}

// Compare public observations across two distinct package identities.
macro_rules! state {
    ($term:ident) => {{
        let cursor = $term.cursor();
        (
            (cursor.row, cursor.column, cursor.visible),
            $term.history_size(),
            $term.sync_pending(),
            $term.is_alternate_screen(),
            $term.title(),
            $term.bell_count(),
            $term.text(),
            format!("{:?}", $term.take_damage()),
            format!("{:?}", $term.drain_clipboard_events()),
        )
    }};
}

macro_rules! cell {
    ($c:ident) => {
        (
            $c.character(),
            $c.combining(),
            $c.link(),
            $c.attributes().bits(),
            format!(
                "{:?}/{:?}/{:?}",
                $c.foreground(),
                $c.background(),
                $c.underline()
            ),
        )
    };
}

fn compare(bytes: &[u8], seed: u64) {
    let mut random = Random(seed);
    let mut old = reference::Terminal::new(5, 23, 16);
    let mut new = lipan_vt::Terminal::new(5, 23, 16);
    let (mut expected, mut replies) = (Vec::new(), Vec::new());
    let mut rest = bytes;
    for step in 0..4 {
        let len = if step == 3 {
            rest.len()
        } else {
            random.next(rest.len() / 2 + 1)
        };
        let (mut batch, tail) = rest.split_at(len);
        rest = tail;
        while !batch.is_empty() {
            let count = match seed % 3 {
                0 => batch.len(),
                1 => 1,
                _ => 1 + random.next(31),
            };
            let (part, tail) = batch.split_at(count.min(batch.len()));
            old.feed_with(part, |b| expected.extend_from_slice(b));
            new.feed_with(part, |b| replies.extend_from_slice(b));
            batch = tail;
        }
        if step == 3 {
            old.flush_sync(|b| expected.extend_from_slice(b));
            new.flush_sync(|b| replies.extend_from_slice(b));
        }
        assert_eq!(expected, replies, "responses, seed {seed}, step {step}");
        assert_eq!(state!(old), state!(new), "seed {seed}, step {step}");
        for index in 0..old.total_lines() {
            let a = old.row(index).unwrap();
            let b = new.row(index).unwrap();
            assert_eq!(
                a.wrapped(),
                b.wrapped(),
                "wrap, seed {seed}, step {step}, row {index}"
            );
            assert_eq!(a.cells().len(), b.cells().len());
            for (col, (x, y)) in a.cells().iter().zip(b.cells()).enumerate() {
                assert_eq!(
                    cell!(x),
                    cell!(y),
                    "seed {seed}, step {step}, row {index}, column {col}"
                );
            }
        }
        if step != 3 {
            let (rows, cols) = (1 + random.next(8) as u16, 1 + random.next(32) as u16);
            old.resize(rows, cols);
            new.resize(rows, cols);
        }
    }
}

fn main() {
    let mut corpus: Vec<_> = fs::read_dir("target/tests/fixtures/terminal-corpus")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "vt"))
        .collect();
    corpus.sort();
    assert!(!corpus.is_empty());
    for path in &corpus {
        eprintln!("checking {}", path.display());
        let bytes = fs::read(path).unwrap();
        for seed in 0..3 {
            compare(&bytes, seed);
        }
    }
    let count = std::env::args().nth(1).map_or(1000, |s| s.parse().unwrap());
    for seed in 0..count {
        compare(&Random(seed).stream(), seed);
    }
    println!(
        "Passed {} corpus schedules and {count} generated streams",
        corpus.len() * 3
    );
}
