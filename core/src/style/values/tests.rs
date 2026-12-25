use std::borrow::Cow;

use super::{MAX_VALUE_BYTES, Substitution, VarError, append_value, substitute_vars};

#[test]
fn substitution_borrows_literals_within_the_input_budget() {
    let lookup = |_: &str| Some("3pt");
    assert!(matches!(
        substitute_vars("2pt", &lookup, 32, None),
        Ok(Cow::Borrowed("2pt"))
    ));
    assert!(matches!(
        substitute_vars("var(--x)", &lookup, 32, None),
        Ok(Cow::Owned(value)) if value == "3pt"
    ));
    let oversized = "a".repeat(MAX_VALUE_BYTES + 1);
    assert_eq!(
        substitute_vars(&oversized, &lookup, 32, None),
        Err(VarError::Budget)
    );
}

#[test]
fn substitution_stops_at_the_work_and_output_bounds() {
    let mut resolver = Substitution {
        lookup: &|_| Some("x"),
        cache: None,
        steps: 1,
        stack: Vec::new(),
    };
    let mut out = String::new();
    assert_eq!(
        resolver.expand("var(--a)var(--b)", 2, &mut out),
        Err(VarError::Budget)
    );
    assert_eq!(out, "x");

    let mut out = "x".repeat(MAX_VALUE_BYTES - 1);
    assert!(append_value(&mut out, "y").is_ok());
    assert_eq!(append_value(&mut out, "z"), Err(VarError::Budget));
    assert_eq!(out.len(), MAX_VALUE_BYTES);
}
