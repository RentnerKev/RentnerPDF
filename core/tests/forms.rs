mod common;

use rentnerpdf::ErrorCode;
use rentnerpdf::interpreter::syntax::Pdf;
use rentnerpdf::interpreter::syntax::object::{Array, Dict, Name, Stream, String as PdfString};
use serde_json::{Value, json};

fn document() -> Value {
    let rect = json!({"x":10,"y":12,"width":80,"height":18});
    json!({
        "v":1,"pages":[{"size":{"width":200,"height":200}},{"size":{"width":200,"height":200}}],
        "formFields":[
            {"type":"checkbox","name":"later","label":"Later","page":2,"rect":rect},
            {"type":"text","name":"person","label":"Your name","page":1,"rect":rect,"value":"Ada"},
            {"type":"checkbox","name":"agree","label":"I agree","page":1,"rect":{"x":10,"y":40,"width":16,"height":16},"checked":true}
        ]
    })
}

fn dict<'a>(parent: &Dict<'a>, key: &[u8]) -> Dict<'a> {
    parent.get(key).expect("dictionary")
}

fn dictionaries<'a>(parent: &Dict<'a>, key: &[u8]) -> Vec<Dict<'a>> {
    parent.get::<Array>(key).expect("array").iter().collect()
}

fn string(parent: &Dict<'_>, key: &[u8]) -> Vec<u8> {
    parent
        .get::<PdfString>(key)
        .expect("string")
        .as_bytes()
        .to_vec()
}

fn name(parent: &Dict<'_>, key: &[u8]) -> String {
    parent.get::<Name>(key).expect("name").as_str().to_owned()
}

#[test]
fn field_tree_page_annotations_and_appearances_are_linked_in_tab_order() {
    let bytes = common::engine()
        .render(document().to_string().as_str())
        .unwrap();
    let pdf = Pdf::new(bytes).unwrap();
    let root = pdf.xref().get::<Dict>(pdf.xref().root_id()).unwrap();
    let fields = dictionaries(&dict(&root, b"AcroForm"), b"Fields");
    let names: Vec<_> = fields.iter().map(|field| string(field, b"T")).collect();
    assert_eq!(
        names,
        [b"person".to_vec(), b"agree".to_vec(), b"later".to_vec()]
    );
    let first = pdf.page(0).expect("first page");
    let page = first.raw();
    let widgets = dictionaries(page, b"Annots");
    assert_eq!(name(page, b"Tabs"), "S");
    assert_eq!(widgets.len(), 2);
    for (field, widget) in fields.iter().zip(&widgets) {
        assert_eq!(name(widget, b"Subtype"), "Widget");
        assert_eq!(string(&dict(widget, b"Parent"), b"T"), string(field, b"T"));
        let kids = dictionaries(field, b"Kids");
        assert_eq!(kids.len(), 1);
        assert_eq!(
            kids[0].get::<i32>(b"StructParent").unwrap(),
            widget.get::<i32>(b"StructParent").unwrap()
        );
    }
    assert_eq!(string(&fields[0], b"TU"), b"Your name");
    assert_eq!(string(&fields[0], b"V"), b"Ada");
    assert_eq!(string(&fields[0], b"DV"), b"Ada");
    let rect = widgets[0]
        .get::<Array>(b"Rect")
        .unwrap()
        .iter::<f32>()
        .collect::<Vec<_>>();
    assert_eq!(rect, [10.0, 170.0, 90.0, 188.0]);
    let appearance = dict(&widgets[0], b"AP").get::<Stream>(b"N").unwrap();
    assert!(
        appearance
            .decoded()
            .unwrap()
            .windows(3)
            .any(|s| s == b"/Tx")
    );
    assert_eq!(name(&fields[1], b"V"), "Yes");
    assert_eq!(name(&fields[1], b"DV"), "Yes");
    assert_eq!(name(&widgets[1], b"AS"), "Yes");
    let states = dict(&dict(&widgets[1], b"AP"), b"N");
    let painted = |key: &[u8]| {
        states
            .get::<Stream>(key)
            .unwrap()
            .decoded()
            .unwrap()
            .into_owned()
    };
    assert_ne!(painted(b"Off"), painted(b"Yes"));
    let second = pdf.page(1).expect("second page");
    let last = &dictionaries(second.raw(), b"Annots")[0];
    assert_eq!(name(last, b"AS"), "Off");
    let tree = dict(&root, b"StructTreeRoot");
    let body = &dictionaries(&tree, b"K")[0];
    let forms = dictionaries(body, b"K");
    assert_eq!(forms.len(), 3);
    for (element, field) in forms.iter().zip(&fields) {
        assert_eq!(name(element, b"S"), "Form");
        assert_eq!(string(element, b"Alt"), string(field, b"TU"));
        let kids = dictionaries(element, b"K");
        assert_eq!(kids.len(), 1);
        let objr = &kids[0];
        assert_eq!(name(objr, b"Type"), "OBJR");
        assert_eq!(
            string(&dict(&dict(objr, b"Obj"), b"Parent"), b"T"),
            string(field, b"T")
        );
    }
}

#[test]
fn field_coordinates_use_the_physical_overflow_page() {
    let mut input = document();
    input["pages"] = json!([{"size":{"width":200,"height":200}, "children":[
        {"t":"text","text":(0..30).map(|_| "line").collect::<Vec<_>>().join("\n")}
    ]}]);
    let bytes = common::engine().render(input.to_string().as_str()).unwrap();
    let pdf = Pdf::new(bytes).unwrap();
    assert!(pdf.page_count() >= 2);
    let second = pdf.page(1).expect("second page");
    let widgets = dictionaries(second.raw(), b"Annots");
    assert_eq!(widgets.len(), 1);
    assert_eq!(string(&dict(&widgets[0], b"Parent"), b"T"), b"later");
}

#[test]
fn invalid_form_inputs_fail_at_the_field() {
    let engine = common::engine();
    for (property, value) in [
        ("name", json!("agree")),
        ("name", json!("bad.path")),
        ("label", json!(" ")),
        ("page", json!(0)),
        ("page", json!(3)),
        ("rect", json!({"x":180,"y":1,"width":30,"height":18})),
        ("rect", json!({"x":1,"y":1,"width":0,"height":18})),
        ("value", json!("two\nlines")),
    ] {
        let mut input = document();
        input["formFields"][1][property] = value;
        let error = engine.render(input.to_string().as_str()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidDocument);
        let expected = if property == "name" && input["formFields"][1]["name"] == "agree" {
            "formFields[2].name".to_string()
        } else {
            format!("formFields[1].{property}")
        };
        assert_eq!(error.path(), Some(expected.as_str()));
    }
    for standard in ["pdf-a-1b", "pdf-a-3a", "pdf-a-4", "pdf-ua-1"] {
        let mut input = document();
        input["standards"] = json!([standard]);
        let error = engine.render(input.to_string().as_str()).unwrap_err();
        common::assert_error(&error, ErrorCode::StandardViolation, "formFields[0]");
    }
}

#[test]
fn no_fields_preserves_bytes_and_explicitly_untagged_fields_have_no_struct_parent() {
    let engine = common::engine();
    let mut input = document();
    input["tagged"] = json!(false);
    let bytes = engine.render(input.to_string().as_str()).unwrap();
    let pdf = Pdf::new(bytes).unwrap();
    let first = pdf.page(0).expect("first page");
    let widgets = dictionaries(first.raw(), b"Annots");
    assert!(widgets[0].get::<i32>(b"StructParent").is_none());
    input["formFields"] = json!([]);
    let empty = engine.render(input.to_string().as_str()).unwrap();
    input.as_object_mut().unwrap().remove("formFields");
    assert_eq!(empty, engine.render(input.to_string().as_str()).unwrap());
}
