//! Clusters: the smallest pieces of a text a line can break between.

use std::ops::Range;

/// The smallest unit placed on a line: a contiguous text range and the glyphs
/// shaped from it (a grapheme cluster, or several for a ligature). The text
/// range of every glyph feeds ToUnicode and ActualText in the PDF.
#[derive(Debug, Clone, PartialEq)]
pub struct Cluster {
    indices: ClusterIndices,
    /// Advance in points.
    pub(crate) advance: f32,
    flags: ClusterFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::text) struct CompactRange {
    pub(super) start: u32,
    pub(super) end: u32,
}

impl CompactRange {
    pub(in crate::text) fn new(range: &Range<usize>) -> Option<Self> {
        Some(Self {
            start: u32::try_from(range.start).ok()?,
            end: u32::try_from(range.end).ok()?,
        })
    }

    #[inline(always)]
    pub(in crate::text) const fn from_u32(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    #[inline(always)]
    pub(in crate::text) fn get(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }

    #[cfg(target_pointer_width = "32")]
    fn from_usize_range(range: Range<usize>) -> Self {
        Self {
            start: range.start as u32,
            end: range.end as u32,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ClusterIndices {
    Compact {
        text: CompactRange,
        glyphs: CompactRange,
        run: u32,
    },
    /// Custom limits may allow positions beyond the compact range.
    #[cfg(not(target_pointer_width = "32"))]
    Wide(Box<WideIndices>),
}

#[cfg(not(target_pointer_width = "32"))]
#[derive(Debug, Clone, PartialEq)]
struct WideIndices {
    pub(super) text: Range<usize>,
    pub(super) glyphs: Range<usize>,
    pub(super) run: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::text) struct ClusterFlags(u8);

impl ClusterFlags {
    pub(in crate::text) const BREAK_BEFORE: Self = Self(1);
    pub(in crate::text) const GAP_BEFORE: Self = Self(2);
    pub(in crate::text) const HARD_BREAK: Self = Self(4);
    pub(in crate::text) const HANGING: Self = Self(8);
    pub(in crate::text) const HYPHEN: Self = Self(16);
    pub(in crate::text) const EMERGENCY_BEFORE: Self = Self(32);
    pub(in crate::text) const WITHIN_GRAPHEME: Self = Self(64);

    pub(in crate::text) fn with(self, flag: Self, enabled: bool) -> Self {
        Self(if enabled {
            self.0 | flag.0
        } else {
            self.0 & !flag.0
        })
    }

    fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }
}

impl Cluster {
    pub(in crate::text) fn new(
        text: Range<usize>,
        glyphs: Range<usize>,
        run: usize,
        advance: f32,
        flags: ClusterFlags,
    ) -> Self {
        // On 32-bit targets the full range of usize fits in the compact fields.
        #[cfg(target_pointer_width = "32")]
        let indices = ClusterIndices::Compact {
            text: CompactRange::from_usize_range(text),
            glyphs: CompactRange::from_usize_range(glyphs),
            run: run as u32,
        };
        #[cfg(not(target_pointer_width = "32"))]
        let indices = match (
            CompactRange::new(&text),
            CompactRange::new(&glyphs),
            u32::try_from(run),
        ) {
            (Some(text), Some(glyphs), Ok(run)) => ClusterIndices::Compact { text, glyphs, run },
            _ => ClusterIndices::Wide(Box::new(WideIndices { text, glyphs, run })),
        };
        Self {
            indices,
            advance,
            flags,
        }
    }

    pub(in crate::text) fn relocate(
        &self,
        text: Range<usize>,
        glyphs: Range<usize>,
        run: usize,
    ) -> Self {
        Self::new(text, glyphs, run, self.advance, self.flags)
    }

    pub(in crate::text) fn set_flag(&mut self, flag: ClusterFlags, enabled: bool) {
        self.flags = self.flags.with(flag, enabled);
    }

    pub(in crate::text) fn gap_before(&self) -> bool {
        self.flags.contains(ClusterFlags::GAP_BEFORE)
    }

    /// Byte range in [`Paragraph::text`](super::Paragraph::text).
    #[must_use]
    pub fn text(&self) -> Range<usize> {
        match &self.indices {
            ClusterIndices::Compact { text, .. } => text.get(),
            #[cfg(not(target_pointer_width = "32"))]
            ClusterIndices::Wide(indices) => indices.text.clone(),
        }
    }

    /// Indices of the cluster's glyphs in [`Paragraph::glyphs`](super::Paragraph::glyphs), paint order.
    #[must_use]
    pub fn glyphs(&self) -> Range<usize> {
        match &self.indices {
            ClusterIndices::Compact { glyphs, .. } => glyphs.get(),
            #[cfg(not(target_pointer_width = "32"))]
            ClusterIndices::Wide(indices) => indices.glyphs.clone(),
        }
    }

    /// Advance in points.
    #[must_use]
    pub fn advance(&self) -> f32 {
        self.advance
    }

    /// Index of the cluster's run in [`Paragraph::runs`](super::Paragraph::runs).
    #[must_use]
    pub fn run(&self) -> usize {
        match &self.indices {
            ClusterIndices::Compact { run, .. } => *run as usize,
            #[cfg(not(target_pointer_width = "32"))]
            ClusterIndices::Wide(indices) => indices.run,
        }
    }

    /// A regular wrap opportunity before this cluster from the paragraph's
    /// word-breaking or hyphenation rules. A line always ends after a
    /// forced break.
    #[must_use]
    pub fn break_before(&self) -> bool {
        self.flags.contains(ClusterFlags::BREAK_BEFORE)
    }

    /// Whether overflow wrapping may fall back to this grapheme boundary.
    pub(crate) fn emergency_before(&self) -> bool {
        self.flags.contains(ClusterFlags::EMERGENCY_BEFORE)
    }

    /// Whether this cluster continues the grapheme of the one before it.
    pub(in crate::text) fn is_within_grapheme(&self) -> bool {
        self.flags.contains(ClusterFlags::WITHIN_GRAPHEME)
    }

    /// Whether a line that wraps before this cluster ends with a hyphen:
    /// a hyphenation point or the opportunity after a soft hyphen.
    #[must_use]
    pub fn is_hyphenation_point(&self) -> bool {
        self.flags.contains(ClusterFlags::HYPHEN)
    }

    /// Whether this cluster is a forced line break.
    #[must_use]
    pub fn is_hard_break(&self) -> bool {
        self.flags.contains(ClusterFlags::HARD_BREAK)
    }

    /// Whether this cluster is white space that hangs at a line end.
    #[must_use]
    pub fn is_hanging(&self) -> bool {
        self.flags.contains(ClusterFlags::HANGING)
    }
}
