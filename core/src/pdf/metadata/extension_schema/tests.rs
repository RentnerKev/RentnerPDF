use std::borrow::Cow;

use super::XmpWriter;

use super::write_extension_schemas;
use crate::pdf::metadata::xmp::{Namespace, PropertyDescription, Schema, SimpleType};

#[test]
fn extension_schemas_of_same_namespace_are_merged() {
    let ns = Namespace::new("pdfuaid", "http://www.aiim.org/pdfua/ns/id/");
    let builtin = Schema::new(ns.clone()).property(PropertyDescription::new(
        "part",
        SimpleType::Integer,
        "Part",
    ));
    let user = Schema::new(ns)
        .property(PropertyDescription::new(
            "part",
            SimpleType::Integer,
            "Part",
        ))
        .property(PropertyDescription::new(
            "custom",
            SimpleType::Text,
            "Custom",
        ));

    let mut xmp = XmpWriter::new(false);
    write_extension_schemas(&mut xmp, vec![builtin], vec![Cow::Borrowed(&user)]);
    let xmp = xmp.finish();

    assert_eq!(xmp.matches("<pdfaSchema:namespaceURI>").count(), 1);
    assert_eq!(xmp.matches("<pdfaProperty:name>part<").count(), 1);
    assert_eq!(xmp.matches("<pdfaProperty:name>custom<").count(), 1);
}
