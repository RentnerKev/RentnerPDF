//! Prints the support matrix as Markdown, generated from the parser's tables.
//!
//! Run: `cargo run --example support_matrix`

use rentnerpdf_spike_classname_tailwind::support::{
    active_variants, functional_utilities, static_utilities, unsupported_prefixes,
};

fn main() {
    println!("### Functional utilities\n");
    println!("| Root | Negative | Values |");
    println!("| --- | --- | --- |");
    for (root, negative, values) in functional_utilities() {
        let negative = if negative { "yes" } else { "" };
        println!("| `{root}-*` | {negative} | {values} |");
    }
    let statics: Vec<String> = static_utilities().map(|name| format!("`{name}`")).collect();
    println!("\n### Static utilities ({})\n", statics.len());
    println!("{}", statics.join(", "));
    println!("\n### Active variants\n");
    let variants: Vec<String> = active_variants()
        .into_iter()
        .map(|name| format!("`{name}:`"))
        .collect();
    println!("{}", variants.join(", "));
    println!("\n### Recognized but not rendered\n");
    println!("| Prefix | Kind | Advice |");
    println!("| --- | --- | --- |");
    for (prefix, no_effect, advice) in unsupported_prefixes() {
        let kind = if no_effect {
            "no effect on paper"
        } else {
            "unsupported"
        };
        println!("| `{prefix}` | {kind} | {advice} |");
    }
}
