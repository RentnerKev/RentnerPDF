//! The total-fit breaker against brute force (colocated, see 08 – Testing):
//! on synthetic paragraphs of words, spaces and hyphenation points, the
//! breaks it finds have the fewest demerits of all valid break sets. How
//! the breaks look on real text is tested in `tests/text/optimal.rs`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::ops::Range;

use proptest::prelude::*;

use super::{Fitness, MAX_ACTIVE, Node, Options, Segment, Stretch, break_lines};
use crate::test_support::proptest_config;
use crate::text::FontId;
use crate::text::breaking::{self, LineBreak, Measure, TOLERANCE};
use crate::text::fonts::Variation;
use crate::text::model::{Cluster, ClusterFlags, Glyph, Run, ShapedParagraph};

const HYPHEN: f32 = 4.0;

fn ranges(lines: Vec<LineBreak>) -> Vec<Range<usize>> {
    lines.into_iter().map(|line| line.clusters()).collect()
}

/// A word: its width and, if hyphenatable, where its hyphenation point
/// splits it (a fraction of its width).
#[derive(Debug, Clone)]
struct Word {
    width: f32,
    split: Option<f32>,
}

fn cluster(text: Range<usize>, advance: f32, break_before: bool) -> Cluster {
    let flags = ClusterFlags::default().with(ClusterFlags::BREAK_BEFORE, break_before);
    Cluster::new(text, 0..0, 0, advance, flags)
}

fn flagged(mut cluster: Cluster, flag: ClusterFlags) -> Cluster {
    cluster.set_flag(flag, true);
    cluster
}

/// Words separated by spaces of `space` points, one cluster per word part.
fn paragraph(words: &[Word], space: f32) -> ShapedParagraph {
    let mut text = String::new();
    let mut clusters = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            let start = text.len();
            text.push(' ');
            clusters.push(flagged(
                cluster(start..start + 1, space, false),
                ClusterFlags::HANGING,
            ));
        }
        let start = text.len();
        text.push('x');
        match word.split {
            Some(split) => {
                text.push('x');
                clusters.push(cluster(start..start + 1, word.width * split, index > 0));
                clusters.push(flagged(
                    cluster(start + 1..start + 2, word.width * (1.0 - split), true),
                    ClusterFlags::HYPHEN,
                ));
            }
            None => clusters.push(cluster(start..start + 1, word.width, index > 0)),
        }
    }
    let count = clusters.len();
    ShapedParagraph {
        text,
        runs: crate::text::model::SmallOne::One(Run::new(
            FontId::from_index(0),
            Variation::default(),
            crate::ir::FontSynthesis::None,
            1.0,
            None,
            None,
            0,
            *b"Latn",
            0..count,
            0.8,
            0.2,
        )),
        clusters,
        hyphens: vec![Some(Glyph {
            id: 1,
            advance: HYPHEN,
            x_offset: 0.0,
            y_offset: 0.0,
        })],
        ..ShapedParagraph::default()
    }
}

/// The demerits of breaking `segment` into `lines`, or `None` when a line
/// overflows although it has a break opportunity inside.
fn demerits(segment: &Segment<'_>, lines: &[Range<usize>]) -> Option<f64> {
    let clusters = &segment.paragraph.clusters;
    let mut nodes = vec![Node {
        position: segment.range.start,
        fitness: Fitness::Decent,
        flagged: false,
        demerits: 0.0,
        previous: None,
    }];
    for line in lines {
        let width = segment.measure.line_width(line.start, line.end);
        let fits = width <= segment.max_width + TOLERANCE;
        let inner = (line.start + 1..line.end).any(|index| clusters[index].break_before());
        if !fits && inner {
            return None;
        }
        // Summed from scratch: the brute force checks the running sums too.
        let node = segment.candidate(&nodes, None, nodes.len() - 1, line.end, width, fits);
        nodes.push(node);
    }
    nodes.last().map(|node| node.demerits)
}

/// The fewest demerits of all valid break sets, by enumeration.
fn brute_force(segment: &Segment<'_>) -> f64 {
    let (start, end) = (segment.range.start, segment.range.end);
    let breakpoints: Vec<usize> = (start + 1..end)
        .filter(|&index| segment.paragraph.clusters[index].break_before())
        .collect();
    let mut best = f64::INFINITY;
    for mask in 0u32..1 << breakpoints.len() {
        let mut positions = vec![start];
        positions.extend(
            breakpoints
                .iter()
                .enumerate()
                .filter(|(bit, _)| mask & (1 << bit) != 0)
                .map(|(_, &position)| position),
        );
        positions.push(end);
        let lines: Vec<Range<usize>> = positions.windows(2).map(|pair| pair[0]..pair[1]).collect();
        if let Some(demerits) = demerits(segment, &lines) {
            best = best.min(demerits);
        }
    }
    best
}

fn word() -> impl Strategy<Value = Word> {
    (5.0f32..90.0, prop::option::weighted(0.3, 0.2f32..0.8))
        .prop_map(|(width, split)| Word { width, split })
}

proptest! {
    #![proptest_config(proptest_config(96))]

    #[test]
    fn total_fit_breaks_have_the_fewest_demerits(
        words in prop::collection::vec(word(), 1..9),
        space in 2.0f32..8.0,
        max_width in 30.0f32..240.0,
        justify in any::<bool>(),
    ) {
        let paragraph = paragraph(&words, space);
        let measure = Measure::new(&paragraph);
        let options = Options { justify };
        let segment = Segment {
            paragraph: &paragraph,
            measure: &measure,
            max_width,
            options: &options,
            range: 0..paragraph.clusters.len(),
        };
        let lines = ranges(break_lines(&paragraph, &measure, max_width, &options));
        let found = demerits(&segment, &lines).expect("valid breaks");
        let optimum = brute_force(&segment);
        prop_assert!(
            found <= optimum * (1.0 + 1e-9) + 1e-9,
            "found {found}, optimum {optimum}"
        );
        // Greedy breaking is one of the candidates.
        let greedy = ranges(breaking::break_lines(&measure, max_width));
        let greedy = demerits(&segment, &greedy).expect("greedy breaks are valid");
        prop_assert!(found <= greedy * (1.0 + 1e-9) + 1e-9);
    }
}

#[test]
fn pretty_scoring_counts_cjk_gaps_only_inside_the_visible_line() {
    let mut paragraph = paragraph(
        &[Word {
            width: 12.0,
            split: None,
        }],
        4.0,
    );
    paragraph.text = "甲乙 丙".to_owned();
    paragraph.clusters = vec![
        cluster(0..3, 12.0, false),
        flagged(cluster(3..6, 12.0, true), ClusterFlags::GAP_BEFORE),
        flagged(cluster(6..7, 4.0, false), ClusterFlags::HANGING),
        cluster(7..10, 12.0, true),
    ];
    paragraph.runs[0].clusters = 0..4;
    paragraph.runs[0].size = 12.0;
    let measure = Measure::new(&paragraph);
    let options = Options { justify: true };
    let segment = Segment {
        paragraph: &paragraph,
        measure: &measure,
        options: &options,
        max_width: 48.0,
        range: 0..4,
    };
    let mut running = Stretch::default();
    assert_eq!(segment.ratio(Some(&mut running), 0, 1, 12.0), None);
    assert_eq!(segment.ratio(Some(&mut running), 0, 2, 24.0), Some(8.0));
    // At a trailing space the previously counted gap is still the only one.
    assert_eq!(segment.ratio(Some(&mut running), 0, 3, 24.0), Some(8.0));
    // An interior space takes priority when the line continues.
    assert_eq!(segment.ratio(Some(&mut running), 0, 4, 40.0), Some(4.0));
    assert_eq!(segment.ratio(None, 0, 4, 40.0), Some(4.0));
}

#[test]
fn a_hyphen_that_does_not_fit_does_not_end_the_line() {
    // The whole paragraph fits; only the line ending at the hyphenation
    // point inside the last word is too wide with its hyphen.
    let words = [
        Word {
            width: 87.2,
            split: None,
        },
        Word {
            width: 84.5,
            split: None,
        },
        Word {
            width: 5.0,
            split: Some(0.6),
        },
    ];
    let paragraph = paragraph(&words, 7.3);
    let measure = Measure::new(&paragraph);
    let width = 192.9;
    assert!(measure.line_width(0, 5) > width);
    assert!(measure.line_width(0, 6) <= width);
    // One line: the whole paragraph.
    let one_line = std::iter::once(0..6).collect::<Vec<_>>();
    assert_eq!(ranges(breaking::break_lines(&measure, width)), one_line);
    for justify in [false, true] {
        assert_eq!(
            ranges(break_lines(
                &paragraph,
                &measure,
                width,
                &Options { justify }
            )),
            one_line
        );
    }
    // Without room for the last word, the line ends before it.
    assert_eq!(ranges(breaking::break_lines(&measure, 185.0)), [0..4, 4..6]);
    // The same line with another one after it.
    let longer = self::paragraph(
        &[
            &words[..],
            &[Word {
                width: 150.0,
                split: None,
            }],
        ]
        .concat(),
        7.3,
    );
    let lines = break_lines(
        &longer,
        &Measure::new(&longer),
        width,
        &Options { justify: false },
    );
    assert_eq!(ranges(lines), [0..7, 7..8]);
}

#[test]
fn text_that_fits_stays_on_one_line_with_any_number_of_breakpoints() {
    let words = vec![
        Word {
            width: 20.0,
            split: Some(0.5),
        };
        MAX_ACTIVE
    ];
    let paragraph = paragraph(&words, 3.0);
    let measure = Measure::new(&paragraph);
    let count = paragraph.clusters.len();
    let width = measure.line_width(0, count);
    for justify in [false, true] {
        let lines = break_lines(&paragraph, &measure, width, &Options { justify });
        assert_eq!(ranges(lines), std::iter::once(0..count).collect::<Vec<_>>());
    }
}

#[test]
fn a_syllable_whose_hyphen_sticks_out_overflows_less_than_the_word() {
    let words = [Word {
        width: 40.0,
        split: Some(0.5),
    }];
    let paragraph = paragraph(&words, 3.0);
    let measure = Measure::new(&paragraph);
    // 20 fits 22, its hyphen does not; the word overflows by more.
    for lines in [
        breaking::break_lines(&measure, 22.0),
        break_lines(&paragraph, &measure, 22.0, &Options { justify: false }),
    ] {
        assert_eq!(ranges(lines), [0..1, 1..2]);
    }
}

#[test]
fn hyphenation_points_add_the_hyphen_to_the_line() {
    let words = [
        Word {
            width: 40.0,
            split: Some(0.5),
        },
        Word {
            width: 30.0,
            split: None,
        },
    ];
    let paragraph = paragraph(&words, 3.0);
    let measure = Measure::new(&paragraph);
    // 20 + hyphen fits 25; 40 does not.
    let lines = break_lines(&paragraph, &measure, 25.0, &Options { justify: false });
    assert_eq!(ranges(lines), [0..1, 1..3, 3..4]);
    assert!(measure.is_hyphenated(1));
    assert_eq!(measure.line_width(0, 1), 20.0 + HYPHEN);
}
