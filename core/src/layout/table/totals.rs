//! Running sums: the carried-forward and brought-forward rows are built and
//! sized with the widest sum a column reaches; after pagination, each
//! placed row gets its own sums shaped with the cell's text style.

use crate::error::{Error, ErrorCode};
use crate::ir::NumberFormat;
use crate::layout::paginate::{FragmentKind, Pagination};
use crate::layout::text::TextLeaf;
use crate::layout::tree::{BoxId, BoxTree};
use crate::parallel::Parallel;
use crate::table::{TotalsContent, format_value};
use crate::text::{TextContext, Typesetter};

use super::{GeneratedRow, Totals};

impl BoxTree {
    /// The running totals and the generated row of box `row`.
    pub(in crate::layout) fn generated_row(&self, row: BoxId) -> Option<(&Totals, &GeneratedRow)> {
        let table = self.node(row).parent?;
        let totals = self.node(table).table()?.totals.as_deref()?;
        Some((totals, totals.row(row)?))
    }
}

struct Job<'a> {
    node: BoxId,
    leaf: Option<&'a TextLeaf>,
    value: i128,
    format: Option<&'a NumberFormat>,
    width: f32,
}

/// Shapes the sums of every placed running-total row and points its
/// fragment at them; returns the shaped texts.
///
/// # Errors
///
/// Font errors with the table's IR path.
pub(in crate::layout) fn shape_totals(
    tree: &BoxTree,
    pagination: &mut Pagination,
    text: TextContext<'_>,
    parallel: Parallel<'_>,
) -> Result<Vec<TextLeaf>, Error> {
    let mut jobs = Vec::new();
    for page in &mut pagination.pages {
        text.cancel.check()?;
        for fragment in &mut page.fragments {
            let FragmentKind::Totals { sums, texts: range } = &mut fragment.kind else {
                continue;
            };
            let Some((totals, row)) = tree.generated_row(fragment.node) else {
                continue;
            };
            let start = jobs.len();
            for cell in row
                .cells
                .iter()
                .filter(|cell| cell.content == TotalsContent::Sum)
            {
                let node = tree.node(cell.text);
                let width = node.layout.content_box_width();
                jobs.push(Job {
                    node: cell.text,
                    leaf: tree.text(cell.text),
                    value: sums.get(cell.col).copied().unwrap_or(0),
                    format: totals.formats.get(cell.col).and_then(Option::as_ref),
                    width,
                });
            }
            *range = start..jobs.len();
        }
    }
    let shape = |typesetter: &mut Typesetter<'_>, leaf: &TextLeaf, text: &str, width: f32| {
        typesetter.check_cancel()?;
        leaf.with_text(typesetter, text, width)
    };
    let shaped = parallel.map(
        jobs.len(),
        || {
            let mut typesetter = Typesetter::new(text);
            jobs.iter()
                .map(|job| {
                    let text = format_value(job.value, job.format);
                    Some(shape(&mut typesetter, job.leaf?, &text, job.width))
                })
                .collect()
        },
        || {
            let context = text.owned();
            let jobs: Vec<_> = jobs
                .iter()
                .map(|job| {
                    let text = format_value(job.value, job.format);
                    Some((job.leaf?.without_text(), text, job.width))
                })
                .collect();
            move |claims| {
                let mut typesetter = Typesetter::new(context.context());
                claims.each(|index| {
                    let (leaf, text, width) = jobs[index].as_ref()?;
                    Some(shape(&mut typesetter, leaf, text, *width))
                });
            }
        },
    );
    jobs.iter()
        .zip(shaped)
        .map(|(job, result)| {
            result
                .ok_or_else(|| Error::new(ErrorCode::Internal, "running-total cell without text"))?
                .map_err(|error| error.at(tree.path(job.node)))
        })
        .collect()
}
