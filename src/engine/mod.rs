//! Internal integration interface shared with tui-lipan.
pub use crate::damage::DamageAccumulator;
pub use crate::palette::{Palette, query_color};
use crate::{TerminalCellSize, TerminalClipboardEvent, TerminalDamage};
mod stream;
mod text;
pub use text::*;
mod native;
pub use native::{Cell, DecodedHistorySnapshot, NativeEngine, Row};
/// DEC private mode for SGR-pixel mouse reporting.
pub const SGR_PIXELS_MOUSE: u16 = 1016;

/// DEC private mode for urxvt-style mouse reports.
pub const URXVT_MOUSE: u16 = 1015;

/// Primary device attributes (DA1) reply: a VT220 (`62`) with ANSI color (`22`), as Ghostty sends.
pub const PRIMARY_DEVICE_ATTRIBUTES: &[u8] = b"\x1b[?62;22c";

/// What an engine is built with.
#[derive(Clone, Copy, Debug)]
pub struct EngineConfig {
    pub rows: u16,
    pub cols: u16,
    /// Scrollback lines exposed to callers.
    pub scrollback: usize,
    pub default_cursor_style: EngineCursorStyle,
}

/// Named terminal colors, numbered consistently with stored history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NamedColor {
    Black = 0,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
    Foreground = 256,
    Background,
    Cursor,
    DimBlack,
    DimRed,
    DimGreen,
    DimYellow,
    DimBlue,
    DimMagenta,
    DimCyan,
    DimWhite,
    BrightForeground,
    DimForeground,
}

/// Scratch local to one history walk. A shared immutable row can be
/// decoded once for a series of edits in terminal column coordinates.
#[derive(Default)]
pub struct TextCache<'a> {
    base: Option<&'a str>,
    text: String,
    offsets: Vec<usize>,
    // Whether the style runs of the record with this text keep its text.
    plain: Option<(&'a str, bool)>,
    sgr: super::replay::SgrCache,
}

/// The nonempty base string also identifies the style runs. Its storage
/// belongs exclusively to this record for the duration of a repaint.
pub struct ReplayPatch<'a> {
    pub base: &'a str,
    pub columns: &'a [u16],
    pub chars: &'a [char],
}

/// A cell color as the program set it, before any palette.
///
/// `Named(Red)` (`SGR 31`) and `Indexed(1)` (`SGR 38;5;1`) are kept apart: they render alike but
/// capture differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellColor {
    Named(NamedColor),
    Rgb(u8, u8, u8),
    Indexed(u8),
}

impl CellColor {
    pub const FOREGROUND: Self = Self::Named(NamedColor::Foreground);
    pub const BACKGROUND: Self = Self::Named(NamedColor::Background);
}

/// Per-cell attributes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellAttrs(u16);

impl CellAttrs {
    pub const INVERSE: Self = Self(1);
    pub const BOLD: Self = Self(1 << 1);
    pub const ITALIC: Self = Self(1 << 2);
    pub const UNDERLINE: Self = Self(1 << 3);
    /// Reserved for older cell layouts. See [`RowRead::wrapped`] for the wrap flag.
    const WRAPLINE: Self = Self(1 << 4);
    /// First cell of a double-width glyph.
    pub const WIDE_CHAR: Self = Self(1 << 5);
    /// Second cell of a double-width glyph.
    pub const WIDE_CHAR_SPACER: Self = Self(1 << 6);
    pub const DIM: Self = Self(1 << 7);
    pub const HIDDEN: Self = Self(1 << 8);
    pub const STRIKEOUT: Self = Self(1 << 9);
    /// Last column of a row whose double-width glyph wrapped to the next row.
    pub const LEADING_WIDE_CHAR_SPACER: Self = Self(1 << 10);
    pub const DOUBLE_UNDERLINE: Self = Self(1 << 11);
    pub const UNDERCURL: Self = Self(1 << 12);
    pub const DOTTED_UNDERLINE: Self = Self(1 << 13);
    pub const DASHED_UNDERLINE: Self = Self(1 << 14);
    /// DECSCA protects a glyph from DECSEL and DECSED, independent of SGR.
    pub const PROTECTED: Self = Self(1 << 15);
    pub const ALL_UNDERLINES: Self = Self(
        Self::UNDERLINE.0
            | Self::DOUBLE_UNDERLINE.0
            | Self::UNDERCURL.0
            | Self::DOTTED_UNDERLINE.0
            | Self::DASHED_UNDERLINE.0,
    );
    pub const SPACERS: Self = Self(Self::WIDE_CHAR_SPACER.0 | Self::LEADING_WIDE_CHAR_SPACER.0);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Attributes from raw bits laid out like the constants above. Unknown bits are dropped.
    pub const fn from_bits_truncate(bits: u16) -> Self {
        Self(bits & !Self::WRAPLINE.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl std::ops::BitOr for CellAttrs {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// A hyperlink attached to a cell (`OSC 8`).
pub trait LinkRead: Clone + PartialEq {
    fn uri(&self) -> &str;
}

/// One grid cell, read without copying it.
pub trait CellRead {
    type Link: LinkRead;

    /// The base character. A blank cell holds `' '`.
    fn ch(&self) -> char;
    /// Combining characters after [`Self::ch`].
    fn zerowidth(&self) -> &[char];
    fn fg(&self) -> CellColor;
    fn bg(&self) -> CellColor;
    /// `SGR 58` underline color, when set.
    fn underline_color(&self) -> Option<CellColor>;
    fn attrs(&self) -> CellAttrs;
    fn hyperlink(&self) -> Option<Self::Link>;
    /// Whether this single-column ASCII cell can extend the first cell's
    /// text run without processing links, combining marks or a style change.
    #[inline]
    fn continues_run(&self, first: &Self) -> bool {
        self.attrs() == first.attrs()
            && self.fg() == first.fg()
            && self.bg() == first.bg()
            && self.zerowidth().is_empty()
            && self.hyperlink().is_none()
    }
    /// Blank with default colors and no visible decoration: what trailing-space trimming skips.
    fn is_empty(&self) -> bool;
}

// A pair of standalone Latin letters, Han ideographs or
// pictographs has no joining rule. Exclude emoji modifiers,
// regional indicators and cells with any prior suffix (GB11).
fn standalone(c: char) -> bool {
    matches!(c, ' '..='\u{2ff}' | '\u{3400}'..='\u{9fff}'
                | '\u{1f300}'..='\u{1f3fa}' | '\u{1f400}'..='\u{1faff}')
}

#[inline]
pub fn simple_grapheme_break(cell: &impl CellRead, c: char) -> bool {
    standalone(c) && standalone(cell.ch()) && cell.zerowidth().is_empty()
}

/// A stored scalar needs explicit positioning if it may join its
/// neighbor or if measuring it as plain text would change its width.
#[inline]
pub fn needs_scalar_layout(ch: char, wide: bool) -> bool {
    use unicode_width::UnicodeWidthChar;
    !matches!(ch, ' '..='~')
        && (matches!(ch, '\u{1f3fb}'..='\u{1f3ff}')
            || ch
                .width()
                .is_some_and(|measured| measured != 1 + usize::from(wide)))
}

/// One grid row.
pub trait RowRead {
    type Cell: CellRead;

    /// Every column of the row, left to right.
    fn cells(&self) -> &[Self::Cell];
    /// The row's text continues on the next row (a soft wrap).
    fn wrapped(&self) -> bool;
}

/// Cursor shape as the program asked for it with `DECSCUSR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineCursorShape {
    Block,
    Underline,
    Beam,
    HollowBlock,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineCursorStyle {
    pub shape: EngineCursorShape,
    pub blinking: bool,
}

/// A grid point on the live screen: `line` counts from the top of the live screen, so history is
/// negative.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridPoint {
    pub line: i32,
    pub column: usize,
}

/// The pen the cursor writes with: what a replay has to restore after the grid.
#[derive(Clone)]
pub struct CursorTemplate<L> {
    pub fg: CellColor,
    pub bg: CellColor,
    pub attrs: CellAttrs,
    pub underline_color: Option<CellColor>,
    pub hyperlink: Option<L>,
}

/// VT state needed to resume editing after the last row is repainted.
pub struct ReplayState<'a> {
    pub origin: bool,
    pub margins: std::ops::Range<usize>,
    pub tabs: &'a [bool],
}

/// DEC Special Graphics designation per G set and the current GL locking shift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Charsets {
    pub graphics: [bool; 4],
    pub active: u8,
}

#[derive(Clone)]
pub struct ReplayPosition<L> {
    pub charsets: Charsets,
    pub point: GridPoint,
    pub pen: CursorTemplate<L>,
    pub pending_wrap: bool,
}

/// Terminal modes observed by a host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeFlags(u32);

impl ModeFlags {
    pub const SHOW_CURSOR: Self = Self(1);
    pub const APP_CURSOR: Self = Self(1 << 1);
    pub const APP_KEYPAD: Self = Self(1 << 2);
    pub const MOUSE_REPORT_CLICK: Self = Self(1 << 3);
    pub const BRACKETED_PASTE: Self = Self(1 << 4);
    pub const SGR_MOUSE: Self = Self(1 << 5);
    pub const MOUSE_MOTION: Self = Self(1 << 6);
    pub const LINE_WRAP: Self = Self(1 << 7);
    pub const FOCUS_IN_OUT: Self = Self(1 << 8);
    pub const ALT_SCREEN: Self = Self(1 << 9);
    pub const MOUSE_DRAG: Self = Self(1 << 10);
    pub const UTF8_MOUSE: Self = Self(1 << 11);
    pub const DISAMBIGUATE_ESC_CODES: Self = Self(1 << 12);
    pub const REPORT_EVENT_TYPES: Self = Self(1 << 13);
    pub const REPORT_ALTERNATE_KEYS: Self = Self(1 << 14);
    pub const REPORT_ALL_KEYS_AS_ESC: Self = Self(1 << 15);
    pub const REPORT_ASSOCIATED_TEXT: Self = Self(1 << 16);
    /// `DECSET 1016`, SGR-pixel mouse reports.
    pub const SGR_PIXELS_MOUSE: Self = Self(1 << 17);
    /// `DECSET 9`, X10 compatibility tracking.
    pub const MOUSE_X10: Self = Self(1 << 18);
    /// `DECSET 1015`, urxvt-style mouse reports.
    pub const URXVT_MOUSE: Self = Self(1 << 19);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn set(&mut self, other: Self, enabled: bool) {
        if enabled {
            self.0 |= other.0;
        } else {
            self.0 &= !other.0;
        }
    }
}

/// What the engine did to its grids while parsing one stretch of bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridStep {
    /// History lines that fell off the top, each counted once.
    pub evicted: usize,
    /// The child sent `RIS`: both grids were replaced and every line anchor is gone.
    pub reset: bool,
    /// The alternate screen was left (possibly reopened afterwards).
    pub left_alt_screen: bool,
    /// A grid operation completed, as opposed to state-only sequences.
    pub grid_mutated: bool,
}

impl GridStep {
    pub fn merge(&mut self, other: Self) {
        self.evicted += other.evicted;
        self.reset |= other.reset;
        self.left_alt_screen |= other.left_alt_screen;
        self.grid_mutated |= other.grid_mutated;
    }
}

/// Where the observer needs the engine to stop and report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorKind {
    /// Only the position in the reply stream matters.
    Order,
    /// The cursor as the bytes so far left it, committed through any synchronized update.
    Cursor,
}

/// The cursor captured for an [`AnchorKind::Cursor`] anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorAnchor {
    /// Absolute retained line (`0` = oldest history line) of the cursor.
    pub absolute_line: usize,
    pub column: usize,
    pub alt_screen: bool,
}

/// What the observer wants done at an anchor; opaque to the engine apart from its kind.
pub trait EngineAnchor {
    fn kind(&self) -> AnchorKind;
}

/// In-band notifications from an engine, in stream order.
pub trait EngineObserver {
    type Anchor: EngineAnchor;

    /// A reply the engine generated for the child (DA, DSR, color queries, ...).
    fn respond(&mut self, reply: Vec<u8>);
    /// The engine finished a stretch of grid work.
    fn grid_step(&mut self, step: GridStep);
    /// `OSC 7`, `OSC 9;9`, `OSC 22` or `OSC 133`, split on `;`.
    fn osc(&mut self, params: &[&[u8]]);
    /// `CSI > q` / `CSI > 0 q` (XTVERSION).
    fn xtversion_query(&mut self);
    /// `DECSTR` or `RIS`: pointer-shape stacks reset.
    fn pointer_reset(&mut self);
    /// `DECSET`/`DECRST` 47, 1047 or 1049.
    fn alternate_screen(&mut self, active: bool);
    /// Take any pending anchor before parsing continues.
    fn take_anchor(&mut self) -> Option<Self::Anchor>;
    /// Run `anchor` where it landed in the stream; `cursor` is set for [`AnchorKind::Cursor`].
    fn anchor(&mut self, anchor: Self::Anchor, cursor: Option<CursorAnchor>);
}

/// A point to carry through a rewrap: an absolute line and column on one of the two screens.
///
/// Following a point never changes the text, the wraps or the evictions. A point beside the text
/// of its line keeps its distance to that text. If no cell is left there, its column is past the
/// right margin, at or above the number of columns. Pass that column back at the next resize, and
/// the point returns once the screen is wide enough. On a row that wraps, a column past the margin
/// counts as the last cell. A point on a blank row at the bottom is gone if the rewrap needs that
/// row. Points on the alternate screen are not followed, since a resize only crops it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackedPoint {
    pub absolute_line: usize,
    pub column: u16,
    pub alt_screen: bool,
}

/// The start of the prompt being edited, so a resize can erase and reflow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromptAnchor {
    pub absolute_line: usize,
    pub column: usize,
}

pub struct ResizeRequest<'a> {
    pub rows: u16,
    pub cols: u16,
    /// The active shell prompt, erased before the reflow so the shell's redraw is not additive.
    pub prompt: Option<PromptAnchor>,
    /// Points to follow through a column change; `None` skips tracking entirely.
    pub track: Option<&'a [TrackedPoint]>,
}

pub struct ResizeOutcome {
    /// History lines that fell off the top.
    pub evicted: usize,
    /// Where the prompt anchor landed, in pre-eviction coordinates; `None` drops it.
    pub prompt: Option<PromptAnchor>,
    /// For each tracked point, the line and column where it landed, or `None` when it went off the
    /// bottom or is on the alternate screen. Lines already account for `evicted`.
    ///
    /// A negative line fell off the top: -1 was right above the oldest retained line. Something
    /// taller than one row that starts there can still reach into the retained lines. Rows that a
    /// lower height pushed out before the rewrap count as they were, with their old column.
    ///
    /// A column can be at or above the number of columns, see [`TrackedPoint`]. Check both before
    /// indexing cells.
    ///
    /// `None` overall when the resize rewrapped no text. Points then keep their column, and their
    /// line only shifts up by `evicted`. Rows cut off at the bottom are gone.
    pub relocated: Option<Vec<Option<(i64, u16)>>>,
}

/// Absolute line of a live-screen-relative `line`, clamped at the oldest retained line.
pub fn absolute_line(history_size: usize, line: i32) -> usize {
    usize::try_from((i64::from(line) + history_size as i64).max(0)).unwrap_or(0)
}

/// The live-screen-relative line of viewport `row` at `display_offset`.
pub fn viewport_line(display_offset: usize, row: usize) -> i32 {
    row as i32 - display_offset as i32
}
