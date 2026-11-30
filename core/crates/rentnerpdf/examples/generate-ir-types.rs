//! Writes `web/src/ir/ir.generated.ts` from the Rust IR types (D-06).
//!
//! Run from the repository root with `bun run ir:generate`. The order is
//! fixed, so the output is deterministic and CI can check it for drift.

use std::path::Path;

use rentnerpdf::ir::{
    CustomPageSize, Document, Meta, NamedPageSize, Node, Orientation, Page, PageSize, TextNode,
    ViewNode,
};
use ts_rs::{Config, TS};

fn main() -> std::io::Result<()> {
    let config = Config::new();
    let declarations = [
        Document::decl(&config),
        Meta::decl(&config),
        Page::decl(&config),
        PageSize::decl(&config),
        NamedPageSize::decl(&config),
        CustomPageSize::decl(&config),
        Orientation::decl(&config),
        Node::decl(&config),
        ViewNode::decl(&config),
        TextNode::decl(&config),
    ];
    let mut output = String::from(
        "// Generated from core/crates/rentnerpdf/src/ir.rs by `bun run ir:generate`. Do not edit.\n",
    );
    for declaration in declarations {
        output.push_str("\nexport ");
        output.push_str(&declaration);
        output.push('\n');
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/ir/ir.generated.ts");
    std::fs::write(path, output)
}
