//! Standalone benchmark runner for local `lipan-vt`.

use lipan_vt::integration::CellRead;
use lipan_vt::{Cell, CellAttrs, CellColor, NamedColor, Terminal, TerminalDamage};
use standalone_vt_common::canonical::{
    ATTR_BOLD, ATTR_DIM, ATTR_HIDDEN, ATTR_INVERSE, ATTR_ITALIC, ATTR_STRIKEOUT, ATTR_UNDERLINE,
    ATTR_WIDE, ATTR_WIDE_SPACER, CanonicalCell, CanonicalColor, CanonicalCursor, ViewportMirror,
    hash_combining_chars,
};
use standalone_vt_common::runner::{VtEngine, run_cli};

struct LipanEngine {
    vt: Terminal,
}

#[inline]
fn map_color(c: CellColor) -> CanonicalColor {
    match c {
        CellColor::Indexed(idx) => CanonicalColor::Indexed(idx),
        CellColor::Rgb(r, g, b) => CanonicalColor::Rgb(r, g, b),
        CellColor::Named(named) => match named {
            NamedColor::Black => CanonicalColor::Indexed(0),
            NamedColor::Red => CanonicalColor::Indexed(1),
            NamedColor::Green => CanonicalColor::Indexed(2),
            NamedColor::Yellow => CanonicalColor::Indexed(3),
            NamedColor::Blue => CanonicalColor::Indexed(4),
            NamedColor::Magenta => CanonicalColor::Indexed(5),
            NamedColor::Cyan => CanonicalColor::Indexed(6),
            NamedColor::White => CanonicalColor::Indexed(7),
            NamedColor::BrightBlack => CanonicalColor::Indexed(8),
            NamedColor::BrightRed => CanonicalColor::Indexed(9),
            NamedColor::BrightGreen => CanonicalColor::Indexed(10),
            NamedColor::BrightYellow => CanonicalColor::Indexed(11),
            NamedColor::BrightBlue => CanonicalColor::Indexed(12),
            NamedColor::BrightMagenta => CanonicalColor::Indexed(13),
            NamedColor::BrightCyan => CanonicalColor::Indexed(14),
            NamedColor::BrightWhite => CanonicalColor::Indexed(15),
            NamedColor::Foreground
            | NamedColor::Background
            | NamedColor::Cursor
            | NamedColor::DimBlack
            | NamedColor::DimRed
            | NamedColor::DimGreen
            | NamedColor::DimYellow
            | NamedColor::DimBlue
            | NamedColor::DimMagenta
            | NamedColor::DimCyan
            | NamedColor::DimWhite
            | NamedColor::BrightForeground
            | NamedColor::DimForeground => CanonicalColor::Default,
        },
    }
}

#[inline]
fn map_cell(cell: &Cell) -> CanonicalCell {
    let a = cell.attributes();
    let mut attrs = 0u16;
    if a.contains(CellAttrs::BOLD) {
        attrs |= ATTR_BOLD;
    }
    if a.contains(CellAttrs::ITALIC) {
        attrs |= ATTR_ITALIC;
    }
    if a.intersects(CellAttrs::ALL_UNDERLINES) {
        attrs |= ATTR_UNDERLINE;
    }
    if a.contains(CellAttrs::DIM) {
        attrs |= ATTR_DIM;
    }
    if a.contains(CellAttrs::INVERSE) {
        attrs |= ATTR_INVERSE;
    }
    if a.contains(CellAttrs::STRIKEOUT) {
        attrs |= ATTR_STRIKEOUT;
    }
    if a.contains(CellAttrs::HIDDEN) {
        attrs |= ATTR_HIDDEN;
    }
    if a.contains(CellAttrs::WIDE_CHAR) {
        attrs |= ATTR_WIDE;
    }
    if a.intersects(CellAttrs::SPACERS) {
        attrs |= ATTR_WIDE_SPACER;
    }
    CanonicalCell::new(
        cell.character(),
        hash_combining_chars(cell.combining()),
        attrs,
        map_color(cell.foreground()),
        map_color(cell.background()),
    )
}

// Match the renderer's ASCII run contract. Every destination cell is
// still written, including blanks and the first cell of a damaged span.
fn map_cells(dst: &mut [CanonicalCell], src: &[Cell]) {
    let n = dst.len().min(src.len());
    let mut i = 0;
    while i < n {
        let first = &src[i];
        let mapped = map_cell(first);
        dst[i] = mapped;
        i += 1;
        if !matches!(mapped.ch, ' '..='~')
            || !first.combining().is_empty()
            || mapped.attrs & (ATTR_WIDE | ATTR_WIDE_SPACER) != 0
        {
            continue;
        }
        while i < n {
            let cell = &src[i];
            let ch = cell.character();
            if !matches!(ch, ' '..='~') || !cell.continues_run(first) {
                break;
            }
            dst[i] = CanonicalCell { ch, ..mapped };
            i += 1;
        }
    }
}

impl VtEngine for LipanEngine {
    const NAME: &'static str = "lipan-vt";
    const VERSION: &'static str = "local";
    const SUPPORTS_MODE_2027: bool = true;
    const SUPPORTS_IDLE_COMPRESS: bool = false;

    fn new(rows: u16, cols: u16, history: usize) -> Self {
        let mut vt = Terminal::new(rows, cols, history);
        vt.set_grapheme_clustering(false);
        Self { vt }
    }

    #[inline]
    fn feed(&mut self, bytes: &[u8]) {
        self.vt.feed(bytes);
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        self.vt.resize(rows, cols);
    }

    fn history_size(&self) -> usize {
        self.vt.history_size()
    }

    fn cursor(&self) -> CanonicalCursor {
        let c = self.vt.cursor();
        CanonicalCursor {
            row: c.row,
            col: c.column,
            visible: c.visible,
        }
    }

    fn extract_text(&self) -> String {
        self.vt.text()
    }

    fn read_full_viewport(&mut self, mirror: &mut ViewportMirror) {
        let hist = self.vt.history_size();
        let rows = self.vt.rows().min(mirror.rows);
        for y in 0..rows {
            if let Some(row) = self.vt.row(hist + y) {
                let dst = mirror.row_mut(y);
                map_cells(dst, row.cells());
            }
        }
        mirror.cursor = self.cursor();
    }

    fn sync_damaged_viewport(&mut self, mirror: &mut ViewportMirror) -> usize {
        let damage = self.vt.take_damage();
        let touched = match damage {
            TerminalDamage::None => 0,
            TerminalDamage::Full => {
                self.read_full_viewport(mirror);
                return self.vt.rows().min(mirror.rows);
            }
            TerminalDamage::Rows(damaged) => {
                let hist = self.vt.history_size();
                let mut count = 0usize;
                for d in damaged {
                    let y = usize::from(d.row);
                    if y >= mirror.rows {
                        continue;
                    }
                    if let Some(row) = self.vt.row(hist + y) {
                        let cells = row.cells();
                        let left = usize::from(d.left).min(cells.len());
                        let right = usize::from(d.right).min(cells.len().saturating_sub(1));
                        let dst = mirror.row_mut(y);
                        let end = (right + 1).min(dst.len()).min(cells.len());
                        if left < end {
                            map_cells(&mut dst[left..end], &cells[left..end]);
                        }
                        count += 1;
                    }
                }
                count
            }
        };
        mirror.cursor = self.cursor();
        touched
    }

    fn reset_damage(&mut self) {
        let _ = self.vt.take_damage();
    }
}

fn main() {
    run_cli::<LipanEngine>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use standalone_vt_common::expected::{
        check_app_expected, check_joined_emoji, check_lines_match, expected_styled_viewport,
    };
    use standalone_vt_common::workloads::{
        APP_RECORDINGS, DEFAULT_COLS, DEFAULT_HISTORY, DEFAULT_ROWS, build_latency_workload,
        build_resize_workload, default_corpus_dir, find_resize_spec, load_corpus_file,
        styled_viewport_line,
    };

    fn feed_clusters<'a>(writes: impl IntoIterator<Item = &'a [u8]>) -> LipanEngine {
        let seed: String = (0..60).map(|i| format!("seed line {i:03}\r\n")).collect();
        let mut engine = LipanEngine::new(DEFAULT_ROWS, DEFAULT_COLS, DEFAULT_HISTORY);
        engine.feed(seed.as_bytes());
        engine.feed(&build_latency_workload("lat-emoji-cluster").setup_bytes);
        for write in writes {
            engine.feed(write);
        }
        engine
    }

    /// Check the grid against the unsplit clusters, independently of the engine.
    fn assert_clusters(engine: &LipanEngine) {
        // This schedule contains only complete two-column clusters and CRLF.
        // Check the retained rows too, including the final partial row.
        let work = build_latency_workload("lat-emoji-cluster");
        let lines = work.writes.split(|w| w == b"\r\n");
        let mut end = (0, 0);
        for (i, line) in lines.enumerate() {
            let row = engine.vt.row(60 + i).unwrap();
            let cells = row.cells();
            for (pair, glyph) in cells.chunks_exact(2).zip(line) {
                let lead = &pair[0];
                assert!(lead.attributes().contains(CellAttrs::WIDE_CHAR));
                assert!(pair[1].attributes().contains(CellAttrs::WIDE_CHAR_SPACER));
                assert!(
                    std::iter::once(lead.character())
                        .chain(lead.combining().iter().copied())
                        .eq(str::from_utf8(glyph).unwrap().chars())
                );
            }
            let width = line.len() * 2;
            assert!(cells[width..].iter().all(|cell| cell.character() == ' '
                && cell.combining().is_empty()
                && cell.attributes() == CellAttrs::empty()));
            end = (60 + i, width);
        }
        let cursor = engine.vt.cursor();
        assert_eq!((engine.vt.history_size() + cursor.row, cursor.column), end);
    }

    #[test]
    fn clustered_latency_writes_keep_every_glyph_and_spacer() {
        let work = build_latency_workload("lat-emoji-cluster");
        assert_clusters(&feed_clusters(work.writes.iter().map(Vec::as_slice)));
    }

    #[test]
    fn fragmented_clusters_leave_the_same_grid_as_unsplit_text() {
        let work = build_latency_workload("lat-emoji-fragmented");
        let stream = work.writes.concat();
        let mut split = feed_clusters(work.writes.iter().map(Vec::as_slice));
        let mut whole = feed_clusters([stream.as_slice()]);
        assert_clusters(&split);
        assert_clusters(&whole);

        assert_eq!(split.extract_text(), whole.extract_text());
        assert_eq!(split.cursor(), whole.cursor());
        assert_eq!(split.history_size(), whole.history_size());
        for y in 0..whole.history_size() + usize::from(DEFAULT_ROWS) {
            let (a, b) = (split.vt.row(y).unwrap(), whole.vt.row(y).unwrap());
            assert_eq!(a.cells(), b.cells(), "row {y}");
            assert_eq!(a.wrapped(), b.wrapped(), "row {y}");
        }
        let [a, b] = [&mut split, &mut whole].map(|engine| {
            let mut view =
                ViewportMirror::new(usize::from(DEFAULT_ROWS), usize::from(DEFAULT_COLS));
            engine.read_full_viewport(&mut view);
            view
        });
        assert_eq!(a.first_diff(&b), None);
    }

    #[test]
    fn run_conversion_matches_scalar_cells_at_every_damage_boundary() {
        let mut term = Terminal::new(1, 64, 0);
        term.set_grapheme_clustering(true);
        term.feed(
            concat!(
                "ABe\u{301}cd界XY👩🏽‍🚀 fg",
                "\x1b[1;31mred\x1b[38;2;50;90;30mRGB\x1b[m",
                "\x1b]8;;https://example.org\x1b\\link\x1b]8;;\x1b\\end",
            )
            .as_bytes(),
        );
        let row = term.row(0).unwrap();
        let cells = row.cells();
        let expected: Vec<_> = cells.iter().map(map_cell).collect();
        for left in 0..cells.len() {
            for end in left..=cells.len() {
                let mut dst = vec![CanonicalCell::default(); end - left];
                map_cells(&mut dst, &cells[left..end]);
                assert_eq!(dst, expected[left..end], "span {left}..{end}");
            }
        }
    }

    #[test]
    fn styled_viewport_matches_independent_expected() {
        let mut eng = LipanEngine::new(DEFAULT_ROWS, DEFAULT_COLS, 200);
        for y in 0..usize::from(DEFAULT_ROWS) {
            eng.feed(styled_viewport_line(y).as_bytes());
        }
        eng.feed(b"\x1b[1;1H");
        let mut mirror = ViewportMirror::new(usize::from(DEFAULT_ROWS), usize::from(DEFAULT_COLS));
        eng.read_full_viewport(&mut mirror);
        let expected = expected_styled_viewport(0, 0);
        assert_eq!(mirror.first_diff(&expected), None);
    }

    #[test]
    fn incremental_damage_matches_fresh_viewport() {
        let mut eng = LipanEngine::new(DEFAULT_ROWS, DEFAULT_COLS, 200);
        for y in 0..usize::from(DEFAULT_ROWS) {
            eng.feed(styled_viewport_line(y).as_bytes());
        }
        let mut mirror = ViewportMirror::new(usize::from(DEFAULT_ROWS), usize::from(DEFAULT_COLS));
        eng.read_full_viewport(&mut mirror);
        eng.reset_damage();
        for i in 0..50 {
            let row = 1 + (i * 7) % 39;
            eng.feed(format!("\x1b[40;1H\x1b[Kline {row:02}\x1b[{row};2H").as_bytes());
            let _ = eng.sync_damaged_viewport(&mut mirror);
        }
        let mut fresh = ViewportMirror::new(usize::from(DEFAULT_ROWS), usize::from(DEFAULT_COLS));
        eng.read_full_viewport(&mut fresh);
        assert_eq!(mirror.first_diff(&fresh), None);
    }

    #[test]
    fn corpus_recordings_and_resize_roundtrip_match_expected() {
        let corpus = default_corpus_dir();
        for rec in APP_RECORDINGS {
            let bytes = load_corpus_file(&corpus, rec.filename);
            let mut eng = LipanEngine::new(rec.rows, rec.cols, rec.history);
            eng.feed(&bytes);
            assert!(
                check_app_expected(rec.id, &eng.extract_text()).is_ok(),
                "corpus check failed for {}",
                rec.id
            );
        }
        for id in [
            "resize-ascii-10k",
            "resize-styled-10k",
            "resize-cjk-10k",
            "resize-emoji-10k",
        ] {
            let mut spec = find_resize_spec(id);
            spec.line_count = 120;
            let (bytes, expected) = build_resize_workload(spec);
            let mut eng = LipanEngine::new(spec.rows, spec.start_cols, spec.history_limit);
            eng.feed(&bytes);
            eng.resize(spec.rows, spec.narrow_cols);
            eng.resize(spec.rows, spec.start_cols);
            assert!(
                check_lines_match(&eng.extract_text(), &expected, true).is_ok(),
                "resize roundtrip failed for {id}"
            );
        }
    }

    #[test]
    fn joined_emoji_wraps_by_its_width_in_each_mode() {
        // Each regional indicator takes one column, so "heart " ends at the margin.
        check_joined_emoji::<LipanEngine>(
            "0003 emoji 🦀 🚀 family 👩\u{200d}👩\u{200d}👧 flag 🇵🇱 heart\n❤\u{fe0f}",
            (1, 1),
        );
    }
}
