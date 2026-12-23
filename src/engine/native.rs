//! Grid edits and semantic callbacks share a single incremental decoder.
//! Both see each dispatch before the next character, preserving cursor anchors.
use super::*;
use std::borrow::Cow;
use std::rc::Rc;

#[derive(Default)]
struct ClipboardQueue {
    events: Vec<TerminalClipboardEvent>,
    used: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct Style {
    fg: CellColor,
    bg: CellColor,
    underline: Option<CellColor>,
    link: Option<Rc<str>>,
    // Keep common emoji sequences in the shared style. Long clusters
    // spill to the heap and still obey the per-cell retention limit.
    combining: smallvec::SmallVec<[char; 4]>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fg: CellColor::FOREGROUND,
            bg: CellColor::BACKGROUND,
            underline: None,
            link: None,
            combining: smallvec::SmallVec::new(),
        }
    }
}

/// One terminal column with its glyph, attributes and colors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cell {
    c: char,
    flags: u16,
    style: Option<Rc<Style>>,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            c: ' ',
            flags: 0,
            style: None,
        }
    }
}

impl LinkRead for Rc<str> {
    #[inline]
    fn uri(&self) -> &str {
        self
    }
}

impl Cell {
    /// OSC 8 hyperlink target, if present.
    #[inline]
    pub fn link(&self) -> Option<&str> {
        self.style.as_ref()?.link.as_deref()
    }

    fn cursor_pen(&self) -> CursorTemplate<Rc<str>> {
        CursorTemplate {
            fg: self.fg(),
            bg: self.bg(),
            attrs: self.attrs(),
            underline_color: self.underline_color(),
            hyperlink: self.hyperlink(),
        }
    }
}

impl CellRead for Cell {
    type Link = Rc<str>;
    #[inline]
    fn ch(&self) -> char {
        self.c
    }
    #[inline]
    fn attrs(&self) -> CellAttrs {
        CellAttrs::from_bits_truncate(self.flags)
    }
    #[inline]
    fn fg(&self) -> CellColor {
        self.style.as_ref().map_or(CellColor::FOREGROUND, |s| s.fg)
    }
    #[inline]
    fn bg(&self) -> CellColor {
        self.style.as_ref().map_or(CellColor::BACKGROUND, |s| s.bg)
    }
    #[inline]
    fn zerowidth(&self) -> &[char] {
        self.style.as_ref().map_or(&[], |s| &s.combining)
    }
    #[inline]
    fn underline_color(&self) -> Option<CellColor> {
        self.style.as_ref().and_then(|s| s.underline)
    }
    #[inline]
    fn hyperlink(&self) -> Option<Self::Link> {
        self.style.as_ref().and_then(|s| s.link.clone())
    }
    #[inline]
    fn continues_run(&self, first: &Self) -> bool {
        self.flags == first.flags
            && match (&self.style, &first.style) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    Rc::ptr_eq(a, b) && a.combining.is_empty() && a.link.is_none()
                }
                _ => false,
            }
    }
    #[inline]
    fn is_empty(&self) -> bool {
        matches!(self.c, ' ' | '\t')
            && self.bg() == CellColor::BACKGROUND
            && self.fg() == CellColor::FOREGROUND
            && !self.attrs().intersects(
                CellAttrs::INVERSE
                    | CellAttrs::ALL_UNDERLINES
                    | CellAttrs::STRIKEOUT
                    | CellAttrs::SPACERS,
            )
            && self.zerowidth().is_empty()
    }
}

/// A physical terminal row, borrowed or decoded from compact history.
pub struct Row<'a> {
    cells: Cow<'a, [Cell]>,
    wrapped: bool,
}

impl RowRead for Row<'_> {
    type Cell = Cell;
    #[inline]
    fn cells(&self) -> &[Cell] {
        &self.cells
    }
    #[inline]
    fn wrapped(&self) -> bool {
        self.wrapped
    }
}
use super::stream::{Params, Perform};
use crate::ModifyOtherKeys;
use grid::Grid;
pub use grid::snapshot::DecodedHistorySnapshot;
use parser::BoundedParser;

mod control;
mod dcs;
mod edit;
mod grid;
mod parser;
mod pens;
mod resume;
mod style;

#[derive(Clone, Default)]
struct SavedCursor {
    x: usize,
    row: grid::SavedRow,
    cols: usize,
    wrapped: bool,
    pen: Cell,
    charsets: [bool; 4],
    charset: usize,
}

impl SavedCursor {
    fn pending_wrap(&self, cols: usize) -> bool {
        // A backtab can leave the pending advance away from the margin.
        self.wrapped && (self.cols == cols || self.x + 1 >= cols)
    }

    /// Clamp to a resized grid as xterm and Alacritty do. Keeping
    /// coordinates outside the grid would make DECRC depend on resize history.
    fn fit(&mut self, rows: usize, cols: usize) {
        if self.cols == 0 {
            return;
        }
        self.wrapped = self.pending_wrap(cols);
        self.x = self.x.min(cols - 1);
        self.row.y = self.row.y.min(rows - 1);
        self.cols = cols;
    }
}

struct Screen {
    grid: Grid,
    pen: Cell,
    saved: SavedCursor,
    keyboard: Vec<u16>,
    keys: u16,
    charsets: [bool; 4],
    charset: usize,
}

impl Screen {
    fn new(config: EngineConfig, limit: usize) -> Self {
        Self {
            grid: Grid::new(config.rows.into(), config.cols.into(), limit),
            pen: Cell::default(),
            saved: SavedCursor::default(),
            keyboard: Vec::new(),
            keys: 0,
            charsets: [false; 4],
            charset: 0,
        }
    }

    fn save(&mut self) {
        self.saved = SavedCursor {
            x: self.grid.x,
            row: grid::SavedRow::new(self.grid.y),
            cols: self.grid.cols,
            wrapped: self.grid.pending_wrap,
            pen: self.pen.clone(),
            charset: self.charset,
            charsets: self.charsets,
        };
    }
}

// Each of these scalars breaks on both sides within this set. Keep
// combining Cyrillic marks, kana voicing marks and Hangul jamo out.
// Precomposed Hangul syllables cannot join one another (GB6–GB8).
fn independent(c: char) -> bool {
    standalone(c)
        || matches!(c, '\u{370}'..='\u{482}' | '\u{48a}'..='\u{52f}'
            | '\u{2500}'..='\u{257f}' | '\u{3000}'..='\u{3029}'
            | '\u{3041}'..='\u{3096}' | '\u{309b}'..='\u{30ff}'
            | '\u{ac00}'..='\u{d7a3}' | '\u{e000}'..='\u{f8ff}')
}

type Accents = [Option<Rc<Style>>; 8];

struct State {
    config: EngineConfig,
    screen: Screen,
    other: Screen,
    flags: ModeFlags,
    tracking: Option<u16>,
    modify_other_keys: ModifyOtherKeys,
    top: usize,
    bottom: usize,
    origin: bool,
    insert: bool,
    newline: bool,
    tabs: Vec<bool>,
    last: Option<char>,
    width_recovery: Option<Box<grid::recovery::Recovery>>,
    damage: DamageAccumulator,
    step: GridStep,
    shape: Option<EngineCursorShape>,
    blink: Option<bool>,
    cursor_color: Option<(u8, u8, u8)>,
    palette: Palette,
    geometry: (u16, u16, TerminalCellSize),
    clipboard: ClipboardQueue,
    title: Option<String>,
    titles: Vec<Option<String>>,
    bells: u64,
    styles: Vec<Rc<Style>>,
    fg256: Option<Box<[Option<Rc<Style>>; 256]>>,
    sgr_cache: style::SgrCache,
    pens: pens::Pens,
    accents: Accents,
    clusters: edit::cluster::Cache,
    boundaries: edit::cluster::Boundaries,
    sync: bool,
    default_grapheme_clustering: bool,
    grapheme_clustering: bool,
    alternate_scroll: bool,
    save_cursor_mode: bool,
    alt_saved_primary: bool,
    saved_modes: control::SavedModes,
    dcs: dcs::DcsState,
    /// Monotonic counter bumped on primary `CSI 3 J` (`ED3`, even when scrollback is already
    /// empty) and on full resets (`RIS` / `TerminalScreen::reset`).
    history_clear_epoch: u64,
}

impl State {
    fn new(config: EngineConfig, default_grapheme_clustering: bool) -> Self {
        let mut flags = ModeFlags::LINE_WRAP;
        flags.set(ModeFlags::SHOW_CURSOR, true);
        Self {
            config,
            screen: Screen::new(config, config.scrollback),
            other: Screen::new(config, 0),
            flags,
            tracking: None,
            modify_other_keys: ModifyOtherKeys::Off,
            top: 0,
            bottom: config.rows.into(),
            origin: false,
            insert: false,
            newline: false,
            tabs: (0..config.cols).map(|i| i % 8 == 0).collect(),
            last: None,
            width_recovery: None,
            damage: DamageAccumulator::default(),
            step: GridStep::default(),
            shape: None,
            blink: None,
            cursor_color: None,
            palette: Palette::default(),
            geometry: (config.rows, config.cols, TerminalCellSize::default()),
            clipboard: ClipboardQueue::default(),
            title: None,
            titles: Vec::new(),
            bells: 0,
            styles: Vec::new(),
            fg256: None,
            sgr_cache: None,
            pens: Default::default(),
            accents: Default::default(),
            clusters: Default::default(),
            boundaries: Default::default(),
            sync: false,
            default_grapheme_clustering,
            grapheme_clustering: default_grapheme_clustering,
            alternate_scroll: true,
            save_cursor_mode: false,
            alt_saved_primary: false,
            saved_modes: control::SavedModes::default(),
            dcs: dcs::DcsState::default(),
            history_clear_epoch: 0,
        }
    }

    fn alt(&self) -> bool {
        self.flags.contains(ModeFlags::ALT_SCREEN)
    }

    fn swap(&mut self) {
        let active = self.alt();
        std::mem::swap(&mut self.screen, &mut self.other);
        self.flags.set(ModeFlags::ALT_SCREEN, !active);
    }

    fn anchor(&self) -> CursorAnchor {
        let g = &self.screen.grid;
        CursorAnchor {
            absolute_line: g.history_size() + g.y,
            column: g.x,
            alt_screen: self.alt(),
        }
    }

    #[inline]
    fn modes(&self) -> ModeFlags {
        let mut flags = self.flags;
        if let Some(flag) = self.tracking.and_then(control::tracking_flag) {
            flags.set(flag, true);
        }
        flags.0 |= u32::from(self.screen.keys & 31) << 12;
        flags
    }

    fn effective_cursor_style(&self) -> EngineCursorStyle {
        let default = self.config.default_cursor_style;
        EngineCursorStyle {
            shape: self.shape.unwrap_or(default.shape),
            blinking: self.blink.unwrap_or(default.blinking),
        }
    }
}

struct Dispatch<'a, O> {
    state: &'a mut State,
    observer: &'a mut O,
    total: GridStep,
    ascii: [u8; 128],
    len: usize,
}

impl<O: EngineObserver> Dispatch<'_, O> {
    #[inline]
    fn print_pending(&mut self) {
        if self.len != 0 {
            self.state.print_ascii(&self.ascii[..self.len]);
            self.len = 0;
        }
    }

    fn flush(&mut self) {
        self.print_pending();
        let step = self.state.take_step();
        self.observer.grid_step(step);
        self.total.merge(step);
    }

    fn anchor(&mut self) {
        if let Some(anchor) = self.observer.take_anchor() {
            self.flush();
            let cursor = (anchor.kind() == AnchorKind::Cursor).then(|| self.state.anchor());
            self.observer.anchor(anchor, cursor);
        }
    }
}

/// The native grid and streaming parser for hosts receiving ordered events.
/// Absolute lines start at the oldest retained row. The first live row is
/// [`Self::history_size`].
/// Use [`crate::Terminal`] for a single screen with a reply callback.
pub struct NativeEngine {
    parser: BoundedParser,
    state: State,
    held: Vec<u8>,
    // The held frame began in Ground state.
    held_ground: bool,
    painted_cursor: Option<GridPoint>,
    painted_cursor_style: EngineCursorStyle,
    painted_cursor_color: Option<(u8, u8, u8)>,
}

impl NativeEngine {
    /// Change the active DEC 2027 setting and its default after a reset.
    pub fn set_default_grapheme_clustering(&mut self, enabled: bool) {
        self.state.width_recovery = None;
        self.state.default_grapheme_clustering = enabled;
        self.state.grapheme_clustering = enabled;
    }

    /// Configured number of scrollback rows above the primary viewport.
    pub fn limit(&self) -> usize {
        self.state.config.scrollback
    }

    /// True between complete sequences with no held frame or partial scalar.
    /// Hosts can use this to distinguish plain reads from continuations.
    #[inline]
    pub fn in_ground(&self) -> bool {
        !self.state.sync && self.parser.stash.is_empty() && self.parser.in_ground()
    }

    fn drive<O: EngineObserver>(&mut self, mut bytes: &[u8], observer: &mut O) -> GridStep {
        // Keep a partial synchronized frame out of snapshots. Bound the
        // buffer even for a child that never closes the update.
        const START: &[u8] = b"\x1b[?2026h";

        let mut d = Dispatch {
            state: &mut self.state,
            observer,
            total: GridStep::default(),
            ascii: [0; 128],
            len: 0,
        };
        if !self.parser.stash.is_empty() {
            bytes = self.parser.join_stash(&mut d, bytes);
            // A completed sequence can open a synchronized update.
            self.held_ground = d.state.sync && self.held.is_empty();
        }
        while !bytes.is_empty() {
            if !d.state.sync {
                if self.parser.in_ground() {
                    d.print_pending();
                    if bytes.len() >= parser::MIN_LINE_BATCH_BYTES && !bytes[..64].contains(&0x1b) {
                        bytes = &bytes[d.state.ingest_lines(bytes)..];
                    }
                    bytes = self.parser.ingest_runs(&mut d, bytes);
                    if !d.state.sync && bytes.len() <= parser::STASH && parser::partial(bytes) {
                        self.parser.stash.extend_from_slice(bytes);
                        break;
                    }
                }
                if !d.state.sync && !bytes.is_empty() {
                    let n = self.parser.resume(&mut d, bytes);
                    bytes = &bytes[n..];
                }
                self.held_ground = d.state.sync && self.held.is_empty();
                continue;
            }
            // Search before copying. A replay can contain hundreds of
            // short frames in one read. Copying the whole unread suffix
            // on each iteration used to make these reads quadratic.
            let input = &bytes[..bytes.len().min(parser::SYNC_LIMIT - self.held.len())];
            let end = parser::sync_end(&self.held, input);
            let take = end.unwrap_or(input.len());
            if end.is_none() && self.held.len() + take < parser::SYNC_LIMIT {
                self.held.extend_from_slice(input);
                break;
            }
            let (frame, remaining) = bytes.split_at(take);
            bytes = remaining;
            // Borrow a complete frame directly. Only a fragmented frame
            // needs contiguous storage for the run parser.
            let mut rest = if self.held.is_empty() {
                frame
            } else {
                self.held.extend_from_slice(frame);
                &self.held[..]
            };
            if std::mem::take(&mut self.held_ground) {
                rest = self.parser.ingest_runs(&mut d, rest);
            }
            // A frame the run parser took whole leaves it in Ground.
            if !rest.is_empty() {
                self.parser.advance(&mut d, rest);
            }
            self.held.clear();
            // A forced commit at the limit also ends the mode, after any
            // queries in the buffered bytes have observed it set.
            d.state.sync = false;
            if self.parser.in_ground()
                && let Some(after) = bytes.strip_prefix(START)
            {
                d.print_pending();
                d.state.dcs.cancel_pending();
                d.anchor();
                d.state.sync = true;
                self.held_ground = true;
                bytes = after;
            }
        }
        d.flush();
        d.total
    }

    fn primary_grid(&self) -> &Grid {
        if self.state.alt() {
            &self.state.other.grid
        } else {
            &self.state.screen.grid
        }
    }

    fn primary_grid_mut(&mut self) -> &mut Grid {
        if self.state.alt() {
            &mut self.state.other.grid
        } else {
            &mut self.state.screen.grid
        }
    }

    /// Compare successive values to detect a history clear or terminal reset.
    pub fn history_clear_epoch(&self) -> u64 {
        self.state.history_clear_epoch
    }

    /// Write primary scrollback in a format accepted by [`DecodedHistorySnapshot::decode`].
    /// The live viewport, parser state and terminal modes are separate.
    /// `Ok(false)` means the host needs VT replay instead. Discard partial
    /// output if the writer reports an I/O error.
    pub fn write_history_snapshot<W: std::io::Write>(
        &self,
        writer: &mut W,
    ) -> std::io::Result<bool> {
        if self.replay_requires_history() {
            return Ok(false);
        }
        let grid = self.primary_grid();
        let source = PrimaryHistoryView {
            grid,
            tabs: &self.state.tabs,
        };
        grid.write_history_snapshot_with_vt(
            |out| super::super::replay::write_history_repaint(&source, out),
            writer,
        )
    }

    fn into_primary_grid(self) -> Grid {
        if self.state.alt() {
            self.state.other.grid
        } else {
            self.state.screen.grid
        }
    }

    /// Prepend the newest remaining rows to primary history at matching width.
    /// Returns the number of rows restored. The optional work budget allows
    /// at least one row per call while room remains. `None` processes the
    /// entire snapshot. Older excess rows are discarded at the history limit.
    pub fn prepend_history_snapshot_step(
        &mut self,
        snapshot: &mut DecodedHistorySnapshot,
        max_work: Option<usize>,
    ) -> std::io::Result<usize> {
        self.primary_grid_mut()
            .prepend_history_snapshot_step(snapshot, max_work)
    }
}

struct PrimaryHistoryView<'a> {
    grid: &'a Grid,
    tabs: &'a [bool],
}

impl super::super::replay::HistoryReplaySource for PrimaryHistoryView<'_> {
    type Cell = Cell;
    type Row<'a>
        = Row<'a>
    where
        Self: 'a;

    #[inline]
    fn history_size(&self) -> usize {
        self.grid.history_size()
    }

    fn row(&self, i: usize) -> Self::Row<'_> {
        Row {
            cells: self.grid.row(i),
            wrapped: self.grid.wrapped(i),
        }
    }

    fn replay_patch(&self, i: usize) -> Option<ReplayPatch<'_>> {
        self.grid.replay_patch(i)
    }

    fn plain_replay_row<'a>(
        &'a self,
        i: usize,
        out: &mut String,
        cache: &mut TextCache<'a>,
        clustered: &mut Option<bool>,
    ) -> bool {
        if let Some(ok) = self.grid.packed_replay(i, out, clustered) {
            return ok;
        }
        self.grid.push_saved_text(i, out, true, cache)
            && (*clustered != Some(true) || out.is_ascii())
            && memchr::memchr2(b'\t', 0x7f, out.as_bytes()).is_none()
    }

    fn tabs(&self) -> &[bool] {
        self.tabs
    }
}

impl NativeEngine {
    /// Create a terminal with an empty primary screen.
    pub fn new(config: EngineConfig) -> Self {
        Self {
            parser: BoundedParser::default(),
            state: State::new(config, false),
            held: Vec::new(),
            held_ground: false,
            painted_cursor: Some(GridPoint { line: 0, column: 0 }),
            painted_cursor_color: None,
            painted_cursor_style: config.default_cursor_style,
        }
    }

    /// Back to a freshly constructed state with the same size and configuration.
    pub fn reset(&mut self) {
        let geometry = self.state.geometry;
        let default = self.state.default_grapheme_clustering;
        let history_clear_epoch = self.state.history_clear_epoch.wrapping_add(1);
        *self = Self::new(self.state.config);
        self.set_default_grapheme_clustering(default);
        self.state.geometry = geometry;
        self.state.damage.mark_full();
        self.state.history_clear_epoch = history_clear_epoch;
    }

    /// Change the cursor used while the child has not set one. Returns whether anything changed.
    pub fn set_default_cursor_style(&mut self, style: EngineCursorStyle) -> bool {
        std::mem::replace(&mut self.state.config.default_cursor_style, style) != style
    }

    /// Colors reported for `OSC 4/10/11 ; ?` queries.
    pub fn set_palette(&mut self, palette: &Palette) {
        self.state.palette = *palette;
    }

    /// Size reported for `CSI 14 t` / `CSI 18 t`.
    pub fn set_report_geometry(&mut self, rows: u16, cols: u16, cell: TerminalCellSize) {
        self.state.geometry = (rows, cols, cell);
    }

    /// Parse `bytes`, notifying `observer` in stream order.
    #[inline]
    pub fn feed<O: EngineObserver>(&mut self, mut bytes: &[u8], observer: &mut O) -> GridStep {
        // A short text read needs no escape dispatcher or ASCII staging
        // buffer. Report its grid step exactly as Dispatch::flush would.
        let ground = self.in_ground();
        // A synchronized update can span many short reads. Even a
        // split terminator must end in 'l' (DECRST) or 'c' (RIS).
        if self.state.sync
            && bytes.len() <= 256
            && self.held.len() + bytes.len() < parser::SYNC_LIMIT
            && !parser::may_end_sync(bytes)
        {
            self.held.extend_from_slice(bytes);
        } else if ground && self.state.print_single(bytes) {
            // Complete single character. No trailing input to stash.
        } else if ground && bytes == b"\r" {
            self.state.carriage_return();
        } else if ground && bytes == b"\n" {
            self.state.line_feed();
        } else if ground && bytes == b"\r\n" {
            self.state.carriage_return();
            self.state.index(true);
        } else if ground
            && bytes.len() >= 16
            && let Some(runs) = parser::short_ascii(bytes, &mut [0; 16])
        {
            let s = &mut self.state;
            debug_assert!(!s.dcs.has_pending());
            for &len in runs {
                let (head, tail) = bytes.split_at(usize::from(len));
                if !head.is_empty() {
                    s.print_ascii(head);
                }
                bytes = match tail {
                    [b'\r', b'\n', rest @ ..] => {
                        s.carriage_return();
                        s.index(true);
                        rest
                    }
                    [b'\r', rest @ ..] => {
                        s.carriage_return();
                        rest
                    }
                    _ => {
                        s.line_feed();
                        &tail[1..]
                    }
                };
            }
            if !bytes.is_empty() {
                s.print_ascii(bytes);
            }
        } else {
            // Tiny fragments rarely contain a whole pair of RGB commands.
            // On longer reads keep alternating escapes and Unicode glyphs
            // together so the run parser can combine their color changes.
            if bytes.len() <= 128
                && !self.state.sync
                && self.parser.in_ground()
                && (bytes.len() <= 32
                    || bytes.is_ascii()
                    || (bytes.len() <= parser::STASH && !bytes.contains(&0x1b)))
            {
                bytes = self.parser.short_prefix(&mut self.state, bytes);
            }
            if !bytes.is_empty() {
                return self.drive(bytes, observer);
            }
        }
        let step = self.state.take_step();
        observer.grid_step(step);
        step
    }

    /// Inside a synchronized update (`DECSET 2026`) whose output is held back.
    #[inline]
    pub fn sync_pending(&self) -> bool {
        self.state.sync
    }

    /// Apply what a synchronized update holds back, ending it.
    pub fn commit_sync<O: EngineObserver>(&mut self, observer: &mut O) -> GridStep {
        let mut d = Dispatch {
            state: &mut self.state,
            observer,
            total: GridStep::default(),
            ascii: [0; 128],
            len: 0,
        };
        self.parser.advance(&mut d, &self.held);
        self.held.clear();
        self.held_ground = false;
        d.state.sync = false;
        d.flush();
        d.total
    }

    /// Reopen the synchronized update [`Self::commit_sync`] ended.
    pub fn resume_sync<O: EngineObserver>(&mut self, observer: &mut O) -> GridStep {
        if !self.parser.stash.is_empty() {
            // Keep byte order: the decoder sees the cut sequence before held bytes.
            // An incomplete sequence dispatches nothing.
            let stash = std::mem::take(&mut self.parser.stash);
            let mut d = Dispatch {
                state: &mut self.state,
                observer,
                total: GridStep::default(),
                ascii: [0; 128],
                len: 0,
            };
            self.parser.advance(&mut d, &stash);
        }
        self.held_ground = false;
        self.state.sync = true;
        GridStep::default()
    }

    /// Viewport rows changed since the last call.
    pub fn take_damage(&mut self) -> TerminalDamage {
        let current = self
            .state
            .flags
            .contains(ModeFlags::SHOW_CURSOR)
            .then(|| self.display_cursor());
        let style = self.cursor_style();
        if self.painted_cursor != current
            || self.painted_cursor_color != self.state.cursor_color
            || self.painted_cursor_style != style
        {
            self.painted_cursor_style = style;
            self.painted_cursor_color = self.state.cursor_color;
            let g = &self.state.screen.grid;
            let previous = std::mem::replace(&mut self.painted_cursor, current);
            if let (Some(a), Some(b)) = (previous, current) {
                if a.line == b.line {
                    self.state.damage.add_row(
                        a.line as usize + g.offset,
                        a.column.min(b.column),
                        a.column.max(b.column),
                        g.rows,
                    );
                    return self.state.damage.take();
                }
                // A vertical cursor move alone changes just two cells. Emit
                // both in viewport order without scanning every row.
                if self.state.damage.is_clean() && a.line.max(b.line) as usize + g.offset < g.rows {
                    let span = |p: GridPoint| crate::DamagedRow {
                        row: (p.line as usize + g.offset) as u16,
                        left: p.column as u16,
                        right: p.column as u16,
                    };
                    let (top, bottom) = if a.line < b.line { (a, b) } else { (b, a) };
                    return TerminalDamage::Rows(vec![span(top), span(bottom)]);
                }
            }
            for p in [previous, current].into_iter().flatten() {
                self.state
                    .damage
                    .add_row(p.line as usize + g.offset, p.column, p.column, g.rows);
            }
        }
        self.state.damage.take()
    }

    /// Resize both grids and follow any tracked points through reflow.
    pub fn resize(&mut self, request: ResizeRequest<'_>) -> ResizeOutcome {
        let s = &mut self.state;
        s.width_recovery = None;
        // A resize commits a provisional scroll without another feed. The host
        // has not heard of it, so its lines still count the row that left.
        let held = std::mem::take(&mut s.step.evicted);
        let mut current = Vec::new();
        let track = request.track;
        let mut request = ResizeRequest { ..request };
        if held != 0 {
            request.prompt = request.prompt.and_then(|mut prompt| {
                prompt.absolute_line = prompt.absolute_line.checked_sub(held)?;
                Some(prompt)
            });
            if let Some(points) = track {
                current.extend_from_slice(points);
                for point in current.iter_mut().filter(|p| !p.alt_screen) {
                    // The held rows get their place below.
                    point.absolute_line =
                        point.absolute_line.checked_sub(held).unwrap_or(usize::MAX);
                }
                request.track = Some(&current);
            }
        }
        let (primary, alt) = if s.alt() {
            (&mut s.other, &mut s.screen)
        } else {
            (&mut s.screen, &mut s.other)
        };
        // DECRC without a DECSC goes home, so an unset position must not move.
        let mut row = primary.saved.row;
        let mut out = primary.grid.resize(&request, false, &mut row);
        if primary.saved.cols != 0 {
            primary.saved.row = row;
        }
        if held != 0 {
            if let (Some(points), Some(landed)) = (track, &mut out.relocated) {
                for (point, landed) in points.iter().zip(landed) {
                    if !point.alt_screen && point.absolute_line < held {
                        let above = (held - point.absolute_line + out.evicted) as i64;
                        *landed = Some((-above, point.column));
                    }
                }
            }
            if let Some(prompt) = &mut out.prompt {
                prompt.absolute_line += held;
            }
            out.evicted += held;
        }
        alt.grid.resize(&request, true, &mut alt.saved.row);
        let (rows, cols) = (usize::from(request.rows), usize::from(request.cols));
        if s.alt_saved_primary {
            // DECSET 1049 saved the hidden primary cursor, which only a
            // resize can move. Keep the saved cursor on the reflowed text.
            primary.save();
        } else {
            primary.saved.fit(rows, cols);
        }
        alt.saved.fit(rows, cols);
        s.tabs.truncate(cols);
        s.tabs.extend((s.tabs.len()..cols).map(|i| i % 8 == 0));
        s.config.rows = request.rows;
        s.config.cols = request.cols;
        s.top = 0;
        s.bottom = request.rows.into();
        s.damage.mark_full();
        out
    }

    /// Number of live screen rows.
    #[inline]
    pub fn screen_lines(&self) -> usize {
        self.state.screen.grid.rows
    }

    /// Number of columns per row.
    #[inline]
    pub fn columns(&self) -> usize {
        self.state.screen.grid.cols
    }

    /// History lines retained above the live screen of the active screen.
    #[inline]
    pub fn history_size(&self) -> usize {
        self.state.screen.grid.history_size()
    }

    /// How far the viewport is scrolled into history.
    #[inline]
    pub fn display_offset(&self) -> usize {
        self.state.screen.grid.offset
    }

    /// Scroll the viewport to `offset` (clamped to the history).
    pub fn scroll_display_to(&mut self, offset: usize) {
        self.state.screen.grid.offset = offset.min(self.history_size());
    }

    #[inline]
    pub fn modes(&self) -> ModeFlags {
        self.state.modes()
    }

    /// Reset and active DEC 2027 grapheme clustering modes.
    pub fn replay_grapheme_modes(&self) -> (bool, bool) {
        (
            self.state.default_grapheme_clustering,
            self.state.grapheme_clustering,
        )
    }

    /// The `modifyOtherKeys` level the program set.
    pub fn modify_other_keys(&self) -> ModifyOtherKeys {
        self.state.modify_other_keys
    }

    /// Changes whenever any mode does, including those [`ModeFlags`] leaves out.
    #[inline]
    pub fn mode_fingerprint(&self) -> u64 {
        let s = &self.state;
        u64::from(s.modes().0)
            | (u64::from(s.tracking.unwrap_or(0)) << 32)
            | ((s.modify_other_keys as u64) << 42)
            | (u64::from(s.grapheme_clustering) << 59)
            | (u64::from(s.insert) << 60)
            | (u64::from(s.newline) << 61)
            | (u64::from(s.origin) << 62)
            | (u64::from(s.alternate_scroll) << 63)
    }

    /// Where the next character goes.
    #[inline]
    pub fn cursor(&self) -> GridPoint {
        let g = &self.state.screen.grid;
        GridPoint {
            line: g.y as i32,
            column: g.x,
        }
    }

    /// Where the cursor is drawn: like [`Self::cursor`], but on the glyph cell of a wide character.
    #[inline]
    pub fn display_cursor(&self) -> GridPoint {
        let g = &self.state.screen.grid;
        let mut p = self.cursor();
        if g.cursor_on_spacer() {
            p.column = p.column.saturating_sub(1);
        }
        p
    }

    #[inline]
    pub fn cursor_style(&self) -> EngineCursorStyle {
        self.state.effective_cursor_style()
    }

    /// `OSC 12` cursor color.
    pub fn cursor_color(&self) -> Option<(u8, u8, u8)> {
        self.state.cursor_color
    }

    pub fn cursor_template(&self) -> CursorTemplate<Rc<str>> {
        self.state.screen.pen.cursor_pen()
    }

    /// Mode 47 or 1047 entered the alternate screen without DECSC, so the
    /// primary saved cursor can differ from the primary cursor.
    pub fn alt_keeps_saved(&self) -> bool {
        self.state.alt() && !self.state.alt_saved_primary
    }

    pub fn insert_mode(&self) -> bool {
        self.state.insert
    }

    pub fn newline_mode(&self) -> bool {
        self.state.newline
    }

    pub fn pending_wrap(&self) -> bool {
        self.state.screen.grid.pending_wrap
    }

    pub fn charsets(&self) -> Charsets {
        let screen = &self.state.screen;
        Charsets {
            graphics: screen.charsets,
            active: screen.charset as u8,
        }
    }

    pub fn saved_cursor(&self) -> Option<ReplayPosition<Rc<str>>> {
        let saved = &self.state.screen.saved;
        (saved.cols != 0).then(|| ReplayPosition {
            point: GridPoint {
                line: saved.row.y as i32,
                column: saved.x,
            },
            pen: saved.pen.cursor_pen(),
            pending_wrap: saved.pending_wrap(self.state.screen.grid.cols),
            charsets: Charsets {
                graphics: saved.charsets,
                active: saved.charset as u8,
            },
        })
    }

    /// Return the active grid margins, origin mode and tab stops.
    pub fn replay_state(&self) -> ReplayState<'_> {
        let s = &self.state;
        ReplayState {
            origin: s.origin,
            margins: s.top..s.bottom,
            tabs: &s.tabs,
        }
    }

    /// `OSC 0/2` title, `None` when unset or reset.
    pub fn title(&self) -> Option<String> {
        self.state.title.clone()
    }

    pub fn bell_count(&self) -> u64 {
        self.state.bells
    }

    /// Pending `OSC 52` stores.
    #[inline]
    pub fn clipboard_event_count(&self) -> usize {
        self.state.clipboard.events.len()
    }

    pub fn drain_clipboard_events(&mut self) -> Vec<TerminalClipboardEvent> {
        std::mem::take(&mut self.state.clipboard).events
    }

    /// A row of the active screen, by absolute line (`< history_size() + screen_lines()`).
    pub fn row(&self, i: usize) -> Row<'_> {
        let grid = &self.state.screen.grid;
        Row {
            cells: grid.row(i),
            wrapped: grid.wrapped(i),
        }
    }

    /// Visit the text and pen of each run, including trailing blanks, and
    /// return the soft wrap flag. Decline without visiting if the snapshot
    /// needs cell layout, hyperlinks or underline decorations.
    pub fn visit_snapshot_runs<'a>(
        &'a self,
        absolute: usize,
        cols: u16,
        scratch: &mut String,
        cache: &mut TextCache<'a>,
        visit: impl FnMut(&str, CellColor, CellColor, CellAttrs),
    ) -> Option<bool> {
        self.state
            .screen
            .grid
            .visit_snapshot_runs(absolute, cols, scratch, cache, visit)
    }

    /// Append the physical line for text export and search.
    pub fn push_line_text<'a>(&'a self, i: usize, out: &mut String, cache: &mut TextCache<'a>) {
        if !self.state.screen.grid.push_saved_text(i, out, false, cache) {
            push_plain_line_text(&self.row(i), out);
        }
    }

    /// Visit each glyph and its stored width on a hard-ended row of
    /// packed graphemes. Decline without visiting on all other rows.
    pub fn visit_packed_row(&self, absolute: usize, visit: impl FnMut(&str, usize)) -> bool {
        self.state.screen.grid.visit_packed_row(absolute, visit)
    }

    /// Append an entire row when the same text serves both search and
    /// display selection. Return its scalar layout and soft wrap flag.
    /// Each scalar occupies a column, with NUL marking a wide continuation.
    /// A declined row leaves the output untouched.
    pub fn push_scalar_row<'a>(
        &'a self,
        i: usize,
        out: &mut String,
        cache: &mut TextCache<'a>,
    ) -> Option<(&'a str, bool)> {
        self.state.screen.grid.push_scalar_row(i, out, cache)
    }

    /// Styled, hard-ended history rows sharing one immutable base during
    /// replay. Edits replace individual scalars without changing style.
    pub fn replay_patch(&self, i: usize) -> Option<ReplayPatch<'_>> {
        self.state.screen.grid.replay_patch(i)
    }

    /// Fill an empty buffer with a hard-ended history row ready for VT
    /// replay. Start and end with default SGR and no open hyperlink.
    /// Update the clustering mode only on success. Other rows need cells.
    pub fn plain_replay_row<'a>(
        &'a self,
        i: usize,
        out: &mut String,
        cache: &mut TextCache<'a>,
        clustered: &mut Option<bool>,
    ) -> bool {
        if let Some(ok) = self.state.screen.grid.packed_replay(i, out, clustered) {
            return ok;
        }
        self.state.screen.grid.push_saved_text(i, out, true, cache)
            && (*clustered != Some(true) || out.is_ascii())
            // HT carries positioning semantics and the decoder can print DEL.
            && memchr::memchr2(b'\t', 0x7f, out.as_bytes()).is_none()
    }

    /// Whether that row soft-wraps into the next, without reading its cells.
    pub fn row_wrapped(&self, i: usize) -> bool {
        self.state.screen.grid.wrapped(i)
    }

    /// Read the grid that should be painted before the continuation bytes.
    pub fn with_replay_screen<R>(&mut self, primary: bool, read: impl FnOnce(&Self) -> R) -> R {
        if primary && self.state.alt() {
            self.with_primary_screen(read)
        } else {
            self.before_provisional_glyph(read)
        }
    }

    /// Run `read` with the primary screen readable as the active one, then put things back.
    pub fn with_primary_screen<R>(&mut self, read: impl FnOnce(&Self) -> R) -> R {
        let alt = self.state.alt();
        if alt {
            self.state.swap();
        }
        let result = read(self);
        if alt {
            self.state.swap();
        }
        result
    }
}
