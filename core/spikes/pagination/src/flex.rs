//! Flex rows computed by Taffy's flexbox algorithm through its low-level API,
//! on our own tree with our own text measurement (no `TaffyTree`).

use taffy::prelude::*;
use taffy::{
    Cache, CacheTree, CalcHandle, LayoutInput, LayoutOutput, compute_cached_layout,
    compute_flexbox_layout, compute_leaf_layout, compute_root_layout,
};

use crate::text;

#[derive(Debug, Clone, Copy)]
pub enum RowItemKind<'a> {
    Text {
        text: &'a str,
        font_size: f32,
        line_height: f32,
    },
    Fixed {
        height: f32,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct RowItem<'a> {
    pub grow: f32,
    pub basis: Option<f32>,
    pub kind: RowItemKind<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemBox {
    pub x: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowLayout {
    pub height: f32,
    pub items: Vec<ItemBox>,
}

struct Node<'a> {
    style: Style,
    kind: Option<RowItemKind<'a>>,
    cache: Cache,
    layout: Layout,
    children: Vec<usize>,
    hoisted: Vec<NodeId>,
}

struct RowTree<'a> {
    nodes: Vec<Node<'a>>,
}

impl RowTree<'_> {
    fn node(&self, id: NodeId) -> &Node<'_> {
        &self.nodes[usize::from(id)]
    }
}

struct Children<'a>(std::slice::Iter<'a, usize>);

impl Iterator for Children<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        self.0.next().copied().map(NodeId::from)
    }
}

impl taffy::TraversePartialTree for RowTree<'_> {
    type ChildIter<'b>
        = Children<'b>
    where
        Self: 'b;

    fn child_ids(&self, id: NodeId) -> Self::ChildIter<'_> {
        Children(self.node(id).children.iter())
    }

    fn child_count(&self, id: NodeId) -> usize {
        self.node(id).children.len()
    }

    fn get_child_id(&self, id: NodeId, index: usize) -> NodeId {
        NodeId::from(self.node(id).children[index])
    }
}

impl taffy::TraverseTree for RowTree<'_> {}

impl taffy::LayoutPartialTree for RowTree<'_> {
    type CustomIdent = String;
    type CoreContainerStyle<'b>
        = &'b Style
    where
        Self: 'b;

    fn get_core_container_style(&self, id: NodeId) -> Self::CoreContainerStyle<'_> {
        &self.node(id).style
    }

    fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
        self.nodes[usize::from(id)].layout = *layout;
    }

    fn resolve_calc_value(&self, _value: CalcHandle, _basis: f32) -> f32 {
        0.0
    }

    fn compute_child_layout(&mut self, id: NodeId, inputs: LayoutInput) -> LayoutOutput {
        compute_cached_layout(self, id, inputs, |tree, id, inputs| {
            let node = &tree.nodes[usize::from(id)];
            match node.kind {
                None => compute_flexbox_layout(tree, id, inputs),
                Some(kind) => compute_leaf_layout(
                    inputs,
                    &node.style,
                    |_value, _basis| 0.0,
                    |known, available| measure(kind, known, available),
                ),
            }
        })
    }
}

impl CacheTree for RowTree<'_> {
    fn cache_get(&self, id: NodeId, inputs: &LayoutInput) -> Option<LayoutOutput> {
        self.node(id).cache.get(inputs)
    }

    fn cache_store(&mut self, id: NodeId, inputs: &LayoutInput, output: LayoutOutput) {
        self.nodes[usize::from(id)].cache.store(inputs, output);
    }

    fn cache_clear(&mut self, id: NodeId) {
        self.nodes[usize::from(id)].cache.clear();
    }
}

// Out-of-flow (absolute) children are not used in this spike; the trait is
// required by the root layout entry point.
impl taffy::LayoutContainingBlock for RowTree<'_> {
    type OofItemStyle<'b>
        = &'b Style
    where
        Self: 'b;

    fn get_oof_item_style(&self, id: NodeId) -> Self::OofItemStyle<'_> {
        &self.node(id).style
    }

    fn clear_hoisted_children(&mut self, id: NodeId) {
        self.nodes[usize::from(id)].hoisted.clear();
    }

    fn add_hoisted_children(&mut self, id: NodeId, hoisted: &[NodeId]) {
        self.nodes[usize::from(id)]
            .hoisted
            .extend_from_slice(hoisted);
    }
}

impl taffy::LayoutFlexboxContainer for RowTree<'_> {
    type FlexboxContainerStyle<'b>
        = &'b Style
    where
        Self: 'b;
    type FlexboxItemStyle<'b>
        = &'b Style
    where
        Self: 'b;

    fn get_flexbox_container_style(&self, id: NodeId) -> Self::FlexboxContainerStyle<'_> {
        &self.node(id).style
    }

    fn get_flexbox_child_style(&self, id: NodeId) -> Self::FlexboxItemStyle<'_> {
        &self.node(id).style
    }
}

fn measure(
    kind: RowItemKind<'_>,
    known: Size<Option<f32>>,
    available: Size<AvailableSpace>,
) -> Size<f32> {
    match kind {
        RowItemKind::Text {
            text: content,
            font_size,
            line_height,
        } => {
            let min = text::min_content_width(content, font_size);
            let max = text::max_content_width(content, font_size);
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::MinContent => min,
                AvailableSpace::MaxContent => max,
                AvailableSpace::Definite(width) => width.min(max).max(min),
            });
            let lines = text::wrap(content, font_size, width).len();
            Size {
                width,
                height: known.height.unwrap_or(lines as f32 * line_height),
            }
        }
        RowItemKind::Fixed { height } => Size {
            width: known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width,
                _ => 0.0,
            }),
            height: known.height.unwrap_or(height),
        },
    }
}

/// Lays out one flex row of `width` with Taffy and returns item boxes.
pub fn layout_row(items: &[RowItem<'_>], width: f32, gap: f32) -> RowLayout {
    let container = Node {
        style: Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FLEX_START,
            gap: Size {
                width: LengthPercentage::length(gap),
                height: LengthPercentage::length(0.0),
            },
            size: Size {
                width: Dimension::length(width),
                height: Dimension::auto(),
            },
            ..Default::default()
        },
        kind: None,
        cache: Cache::new(),
        layout: Layout::with_order(0),
        children: (1..=items.len()).collect(),
        hoisted: Vec::new(),
    };
    let mut nodes = vec![container];
    nodes.extend(items.iter().map(|item| Node {
        style: Style {
            flex_grow: item.grow,
            flex_shrink: 1.0,
            flex_basis: item.basis.map_or(Dimension::auto(), Dimension::length),
            ..Default::default()
        },
        kind: Some(item.kind),
        cache: Cache::new(),
        layout: Layout::with_order(0),
        children: Vec::new(),
        hoisted: Vec::new(),
    }));
    let mut tree = RowTree { nodes };
    compute_root_layout(
        &mut tree,
        NodeId::from(0usize),
        Size {
            width: AvailableSpace::Definite(width),
            height: AvailableSpace::MaxContent,
        },
    );
    RowLayout {
        height: tree.nodes[0].layout.size.height,
        items: tree.nodes[1..]
            .iter()
            .map(|node| ItemBox {
                x: node.layout.location.x,
                width: node.layout.size.width,
                height: node.layout.size.height,
            })
            .collect(),
    }
}
