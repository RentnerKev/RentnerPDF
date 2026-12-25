use super::{
    PDF_A1_ONLY_PROPERTIES, PDF_A1_PREDEFINED_PROPERTIES, PDF_A2_A3_ADDITIONAL_PROPERTIES,
};

#[test]
fn predefined_property_lists_are_sorted() {
    for list in [
        PDF_A1_PREDEFINED_PROPERTIES,
        PDF_A2_A3_ADDITIONAL_PROPERTIES,
        PDF_A1_ONLY_PROPERTIES,
    ] {
        assert!(list.is_sorted_by_key(|(uri, _)| uri));
        assert!(list.iter().all(|(_, names)| names.is_sorted()));
    }
}
