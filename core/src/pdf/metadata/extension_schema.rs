use std::borrow::Cow;

use crate::pdf::configure::ValidationError;
use crate::pdf::serialize::Serializer;

use super::custom::{build_xmp_namespace, merge_schemas, struct_types};
use super::writer::{Array, Namespace as XmpNamespace, RdfCollectionType, XmpWriter};
use super::xmp::{Category, Namespace, PropertyDescription, Schema, ValueType};

/// Registers a validation error for each property and structure field in
/// `schemas` whose value type PDF/A extension schemas can't express.
pub(super) fn check_pdfa_value_types(schemas: &[Cow<Schema>], ser: &mut Serializer) {
    fn is_expressible(value_type: &ValueType) -> bool {
        match value_type {
            ValueType::OrderedArray(item)
            | ValueType::UnorderedArray(item)
            | ValueType::AlternativeArray(item) => !matches!(
                **item,
                ValueType::OrderedArray(_)
                    | ValueType::UnorderedArray(_)
                    | ValueType::AlternativeArray(_)
                    | ValueType::LanguageAlternative
            ),
            _ => true,
        }
    }

    let mut check = |namespace: &Namespace, descriptions: &[PropertyDescription]| {
        for desc in descriptions {
            if !is_expressible(&desc.value_type) {
                ser.register_validation_error(ValidationError::UnsupportedXmpValueType {
                    namespace_uri: namespace.uri().to_string(),
                    property_name: desc.name.clone(),
                });
            }
        }
    };

    for schema in schemas {
        check(&schema.namespace, &schema.properties);
        for desc in &schema.properties {
            for ty in struct_types(&desc.value_type) {
                check(&ty.namespace, &ty.fields);
            }
        }
    }
}

/// The value of `pdfaProperty:valueType` describing `value_type`.
///
/// The property is an "Open Choice of Text" (TechNote 0009, Section 4.4).
fn pdfa_value_type(value_type: &ValueType) -> Cow<'_, str> {
    match value_type {
        ValueType::Simple(ty) => ty.as_str().into(),
        ValueType::LanguageAlternative => "Lang Alt".into(),
        ValueType::OpenChoice(ty, _) => format!("Open Choice of {}", ty.as_str()).into(),
        ValueType::ClosedChoice(ty, _) => format!("Closed Choice of {}", ty.as_str()).into(),
        ValueType::OrderedArray(item) => format!("seq {}", pdfa_value_type(item)).into(),
        ValueType::UnorderedArray(item) => format!("bag {}", pdfa_value_type(item)).into(),
        ValueType::AlternativeArray(item) => format!("alt {}", pdfa_value_type(item)).into(),
        ValueType::PredefinedStruct(ty) => ty.as_str().into(),
        ValueType::Struct(ty) => ty.name.as_str().into(),
    }
}

/// Writes the PDF/A extension schemas for the writer's own `builtin` schemas and
/// the `user` schemas, merging schemas of the same namespace.
pub(crate) fn write_extension_schemas(
    writer: &mut XmpWriter,
    builtin: Vec<Schema>,
    user: Vec<Cow<Schema>>,
) {
    let mut schemas = writer
        .element("schemas", XmpNamespace::PDF_A_EXTENSION)
        .array(RdfCollectionType::Bag);
    for schema in merge_schemas(builtin.into_iter().map(Cow::Owned), user) {
        write_extension_schema(&mut schemas, &schema);
    }
}

fn write_extension_schema(writer: &mut Array<'_>, schema: &Schema) {
    let prefix = build_xmp_namespace(&schema.namespace).prefix();
    let mut structure = writer.element().obj();
    let schema_name = schema
        .name
        .clone()
        .unwrap_or_else(|| format!("{prefix} schema"));
    structure
        .element("schema", XmpNamespace::PDF_A_SCHEMA)
        .value(schema_name);
    structure
        .element("namespaceURI", XmpNamespace::PDF_A_SCHEMA)
        .value(schema.namespace.uri());
    structure
        .element("prefix", XmpNamespace::PDF_A_SCHEMA)
        .value(prefix);

    if !schema.properties.is_empty() {
        let mut properties = structure
            .element("property", XmpNamespace::PDF_A_SCHEMA)
            .array(RdfCollectionType::Seq);
        for desc in &schema.properties {
            let category = match desc.category {
                Category::Internal => "internal",
                Category::External => "external",
            };
            let mut property = properties.element().obj();
            property
                .element("category", XmpNamespace::PDF_A_PROPERTY)
                .value(category);
            property
                .element("description", XmpNamespace::PDF_A_PROPERTY)
                .value(&desc.description);
            property
                .element("name", XmpNamespace::PDF_A_PROPERTY)
                .value(&desc.name);
            property
                .element("valueType", XmpNamespace::PDF_A_PROPERTY)
                .value(pdfa_value_type(&desc.value_type));
        }
    }

    let mut types = Vec::new();
    for desc in &schema.properties {
        for ty in struct_types(&desc.value_type) {
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
    }

    if !types.is_empty() {
        let mut value_types = structure
            .element("valueType", XmpNamespace::PDF_A_SCHEMA)
            .array(RdfCollectionType::Seq);
        for ty in types {
            let mut value = value_types.element().obj();
            value
                .element("type", XmpNamespace::PDF_A_TYPE)
                .value(&ty.name);
            value
                .element("namespaceURI", XmpNamespace::PDF_A_TYPE)
                .value(ty.namespace.uri());
            value
                .element("prefix", XmpNamespace::PDF_A_TYPE)
                .value(build_xmp_namespace(&ty.namespace).prefix());
            value
                .element("description", XmpNamespace::PDF_A_TYPE)
                .value(&ty.description);

            let mut fields = value
                .element("field", XmpNamespace::PDF_A_TYPE)
                .array(RdfCollectionType::Seq);
            for field in &ty.fields {
                let mut field_entry = fields.element().obj();
                field_entry
                    .element("name", XmpNamespace::PDF_A_FIELD)
                    .value(&field.name);
                field_entry
                    .element("valueType", XmpNamespace::PDF_A_FIELD)
                    .value(pdfa_value_type(&field.value_type));
                field_entry
                    .element("description", XmpNamespace::PDF_A_FIELD)
                    .value(&field.description);
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
}
