//! Checks of the rule tables, which the compiler cannot check.

use super::{Check, Select, cii, ubl, words};

#[test]
fn tables_pair_rule_identifiers_with_paths() {
    for (prefix, groups) in [("CII-", cii::GROUPS), ("UBL-", ubl::GROUPS)] {
        for group in groups {
            if let Select::Paths(paths) = group.select {
                assert!(words(paths).all(|path| !path.is_empty()), "{paths:?}");
            }
            for check in group.checks {
                let Check::Rules(_, _, table) = *check else {
                    continue;
                };
                let words: Vec<_> = words(table).collect();
                assert!(words.len().is_multiple_of(2), "{table:?}");
                for pair in words.chunks(2) {
                    assert!(pair[0].starts_with(prefix), "{table:?}");
                    assert!(
                        !pair[1].is_empty() && !pair[1].starts_with(prefix),
                        "{table:?}"
                    );
                }
            }
        }
    }
}
