//! Running sums: the carried-forward and brought-forward rows are built and
//! sized with the widest sum a column reaches; after pagination, each
//! placed row gets its own sums shaped with the cell's text style.

use crate::error::{Error, ErrorCode};
use crate::layout::paginate::{FragmentKind, Pagination};
use crate::layout::text::TextLeaf;
use crate::layout::tree::{BoxId, BoxTree};
use crate::table::{TotalsContent, format_value};
use crate::text::{FontRegistry, Typesetter};

use super::{GeneratedRow, Totals};

impl BoxTree {
    /// The running totals and the generated row of box `row`.
    pub(in crate::layout) fn generated_row(&self, row: BoxId) -> Option<(&Totals, &GeneratedRow)> {
        let table = self.node(row).parent?;
        let totals = self.node(table).table()?.totals.as_deref()?;
        Some((totals, totals.row(row)?))
    }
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
    fonts: &FontRegistry,
) -> Result<Vec<TextLeaf>, Error> {
    let mut typesetter = Typesetter::new(fonts);
    let mut texts = Vec::new();
    for page in &mut pagination.pages {
        for fragment in &mut page.fragments {
            let FragmentKind::Totals { sums, texts: range } = &mut fragment.kind else {
                continue;
            };
            let Some((totals, row)) = tree.generated_row(fragment.node) else {
                continue;
            };
            let start = texts.len();
            for cell in row
                .cells
                .iter()
                .filter(|cell| cell.content == TotalsContent::Sum)
            {
                let node = tree.node(cell.text);
                let leaf = node.text().ok_or_else(|| {
                    Error::new(ErrorCode::Internal, "running-total cell without text")
                })?;
                let value = sums.get(cell.col).copied().unwrap_or(0);
                let format = totals.formats.get(cell.col).and_then(Option::as_ref);
                let layout = &node.layout;
                let width = layout.size.width
                    - layout.padding.left
                    - layout.padding.right
                    - layout.border.left
                    - layout.border.right;
                let shaped = leaf
                    .with_text(&mut typesetter, &format_value(value, format), width)
                    .map_err(|error| error.at(tree.path(cell.text)))?;
                texts.push(shaped);
            }
            *range = start..texts.len();
        }
    }
    Ok(texts)
}
