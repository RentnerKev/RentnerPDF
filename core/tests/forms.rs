mod common;

use rentnerpdf::interpreter::syntax::Pdf;
use rentnerpdf::interpreter::syntax::object::{Array, Dict, Name, Stream, String as PdfString};
use rentnerpdf::{ErrorCode, WarningCode};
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
fn unreadable_form_inputs_fail_at_the_member() {
    let fields = |field: &str| {
        let page = r#"{"size":{"width":200,"height":200}}"#;
        format!(r#"{{"v":1,"pages":[{page}],"formFields":[{field}]}}"#)
    };
    let rect = r#""rect":{"x":8,"y":8,"width":10,"height":24}"#;
    for (field, path) in [
        (
            format!(r#"{{"type":"bogus","name":"a","label":"A","page":1,{rect}}}"#),
            "formFields[0].type",
        ),
        (
            format!(r#"{{"name":"a","label":"A","page":1,"type":"radio","value":7,{rect}}}"#),
            "formFields[0].value",
        ),
        (
            r#"{"type":"text","name":"a","label":"A","page":1,"rect":{"x":8,"y":8,"width":10,"width":20,"height":24}}"#
                .to_owned(),
            "formFields[0].rect.width",
        ),
        (
            format!(r#"{{"type":"text","name":"a","label":"A","page":1,"page":2,{rect}}}"#),
            "formFields[0].page",
        ),
        (
            format!(r#"{{"type":"text","name":"a","name":"b","label":"A","page":1,{rect}}}"#),
            "formFields[0].name",
        ),
        (
            r#"["text","a","A",1,[8,8,10]]"#.to_owned(),
            "formFields[0][4]",
        ),
    ] {
        let error = common::engine().render(fields(&field).as_str()).unwrap_err();
        common::assert_error(&error, ErrorCode::InvalidDocument, path);
    }
    for (field, message) in [
        (r#"["text","a","A",1,[8,8,10,10],"",1]"#, "too many values"),
        (
            r#"["radio","a","A",1,[8,8,10,10],"x"]"#,
            "expected an object",
        ),
        (r#"{"name":"a"}"#, "missing field `type`"),
    ] {
        let error = common::engine().render(fields(field).as_str()).unwrap_err();
        assert!(error.message().contains(message), "{error}");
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

/// A page with fields in the layout.
fn layout(fields: &[Value]) -> Value {
    let children: Vec<_> = fields
        .iter()
        .map(|field| json!({"t":"view","field":field}))
        .collect();
    json!({
        "v":1,"meta":{"title":"Form","lang":"en"},
        "pages":[{"size":{"width":300,"height":400},"children":children}]
    })
}

fn render(input: &Value) -> Pdf {
    let bytes = common::engine().render(input.to_string().as_str()).unwrap();
    Pdf::new(bytes).unwrap()
}

/// The fields of the form by their names.
fn with_fields<T>(pdf: &Pdf, read: impl Fn(&str, &Dict<'_>) -> T) -> Vec<T> {
    let root = pdf.xref().get::<Dict>(pdf.xref().root_id()).unwrap();
    dictionaries(&dict(&root, b"AcroForm"), b"Fields")
        .iter()
        .map(|field| read(&String::from_utf8(string(field, b"T")).unwrap(), field))
        .collect()
}

const REQUIRED: i32 = 1 << 1;
const READ_ONLY: i32 = 1;
const NO_TOGGLE_TO_OFF: i32 = 1 << 14;
const RADIO: i32 = 1 << 15;
const PUSH_BUTTON: i32 = 1 << 16;
const COMBO: i32 = 1 << 17;
const EDIT: i32 = 1 << 18;
const MULTI_SELECT: i32 = 1 << 21;

#[test]
fn every_kind_has_its_type_flags_and_value() {
    let options = json!([{"value":"DE","label":"Germany"},"Austria"]);
    let pdf = render(&layout(&[
        json!({"type":"text","name":"text","label":"Text","value":"Ada","required":true,"maxLength":9}),
        json!({"type":"text","name":"secret","label":"Secret","password":true,"readOnly":true}),
        json!({"type":"radio","name":"pay","label":"Invoice","value":"invoice"}),
        json!({"type":"radio","name":"pay","label":"Debit","value":"debit","checked":true}),
        json!({"type":"select","name":"country","label":"Country","options":options,"value":"DE"}),
        json!({"type":"select","name":"free","label":"Free","options":options,"value":"France","editable":true}),
        json!({"type":"list","name":"list","label":"List","options":options,"values":["DE","Austria"],"multiple":true}),
        json!({"type":"button","name":"reset","label":"Reset","action":"reset"}),
    ]));
    let found = with_fields(&pdf, |name, field| {
        let kind = field.get::<Name>(b"FT").unwrap().as_str().to_owned();
        let flags = field.get::<i32>(b"Ff").unwrap_or(0);
        let kids = dictionaries(field, b"Kids").len();
        (name.to_owned(), kind, flags, kids)
    });
    let expected = [
        ("text", "Tx", REQUIRED, 1),
        ("secret", "Tx", READ_ONLY | 1 << 13, 1),
        ("pay", "Btn", RADIO | NO_TOGGLE_TO_OFF, 2),
        ("country", "Ch", COMBO, 1),
        ("free", "Ch", COMBO | EDIT, 1),
        ("list", "Ch", MULTI_SELECT, 1),
        ("reset", "Btn", PUSH_BUTTON, 1),
    ]
    .map(|(name, kind, flags, kids)| (name.to_owned(), kind.to_owned(), flags, kids));
    assert_eq!(found, expected);

    with_fields(&pdf, |name_of_field, field| match name_of_field {
        "text" => assert_eq!(field.get::<i32>(b"MaxLen"), Some(9)),
        "pay" => {
            assert_eq!(name(field, b"V"), "debit");
            let states: Vec<_> = dictionaries(field, b"Kids")
                .iter()
                .map(|widget| name(widget, b"AS"))
                .collect();
            assert_eq!(states, ["Off", "debit"]);
        }
        "country" => {
            assert_eq!(string(field, b"V"), b"DE");
            let options = field.get::<Array>(b"Opt").unwrap();
            let first = options.iter::<Array>().next().unwrap();
            let pair: Vec<_> = first
                .iter::<PdfString>()
                .map(|text| text.as_bytes().to_vec())
                .collect();
            assert_eq!(pair, [b"DE".to_vec(), b"Germany".to_vec()]);
        }
        "free" => assert_eq!(string(field, b"V"), b"France"),
        "list" => {
            let selected: Vec<_> = field
                .get::<Array>(b"V")
                .unwrap()
                .iter::<PdfString>()
                .map(|text| text.as_bytes().to_vec())
                .collect();
            assert_eq!(selected, [b"DE".to_vec(), b"Austria".to_vec()]);
        }
        _ => {}
    });
}

#[test]
fn buttons_reset_the_form_or_send_its_values() {
    let pdf = render(&layout(&[
        json!({"type":"button","name":"reset","label":"Reset","action":"reset"}),
        json!({"type":"button","name":"send","label":"Send","action":"submit","url":"https://example.com/form"}),
    ]));
    let page = pdf.page(0).expect("a page");
    let actions: Vec<_> = dictionaries(page.raw(), b"Annots")
        .iter()
        .map(|widget| {
            let action = dict(widget, b"A");
            let url = action
                .get::<Dict>(b"F")
                .map(|file| String::from_utf8(string(&file, b"F")).unwrap());
            (name(&action, b"S"), url, action.get::<i32>(b"Flags"))
        })
        .collect();
    assert_eq!(
        actions,
        [
            ("ResetForm".to_owned(), None, None),
            (
                "SubmitForm".to_owned(),
                Some("https://example.com/form".to_owned()),
                // The values as an HTML form sends them.
                Some(4)
            ),
        ]
    );
}

#[test]
fn a_field_without_room_for_its_padding_can_be_used() {
    let field = json!({"type":"text","name":"small","label":"Small"});
    let mut input = layout(&[]);
    input["pages"][0]["children"] = json!([{"t":"view","field":field,"className":"h-1 w-8"}]);
    let pdf = render(&input);
    let page = pdf.page(0).expect("a page");
    let rect: Vec<_> = dictionaries(page.raw(), b"Annots")[0]
        .get::<Array>(b"Rect")
        .unwrap()
        .iter::<f32>()
        .collect();
    assert_eq!(rect, [0.75, 393.25, 23.25, 399.25]);
}

#[test]
fn a_list_without_room_for_its_arrow_stays_in_its_box() {
    let field = json!({"type":"select","name":"small","label":"Small","options":["1"]});
    for dir in ["ltr", "rtl"] {
        let mut input = layout(&[]);
        input["pages"][0]["children"] =
            json!([{"t":"view","field":field,"dir":dir,"className":"h-2 w-8"}]);
        let pdf = render(&input);
        let page = pdf.page(0).expect("a page");
        let rect: Vec<_> = dictionaries(page.raw(), b"Annots")[0]
            .get::<Array>(b"Rect")
            .unwrap()
            .iter::<f32>()
            .collect();
        assert_eq!([rect[0], rect[2]], [0.75, 23.25], "{dir}");
    }
}

#[test]
fn a_field_in_a_header_is_one_field_with_a_widget_on_every_page() {
    let mut input = layout(&[]);
    input["pages"][0]["children"] = json!([
        {"t":"view","className":"h-10 break-after-page"},
        {"t":"view","className":"h-10"}
    ]);
    input["pages"][0]["header"] = json!({
        "t":"view","field":{"type":"text","name":"reference","label":"Reference","value":"42"}
    });
    let pdf = render(&input);
    assert_eq!(pdf.page_count(), 2);
    let kids = with_fields(&pdf, |name, field| {
        (name.to_owned(), dictionaries(field, b"Kids").len())
    });
    assert_eq!(kids, [("reference".to_owned(), 2)]);
}

#[test]
fn placed_fields_follow_those_of_the_layout_on_their_page() {
    let mut input = layout(&[json!({"type":"checkbox","name":"inside","label":"Inside"})]);
    let rect = json!({"x":10,"y":12,"width":80,"height":18});
    input["formFields"] =
        json!([{"type":"text","name":"placed","label":"Placed","page":1,"rect":rect}]);
    let pdf = render(&input);
    let names = with_fields(&pdf, |name, _| name.to_owned());
    assert_eq!(names, ["inside", "placed"]);
}

#[test]
fn a_wrong_field_of_the_layout_fails_at_its_property() {
    let text = json!({"type":"text","name":"a","label":"A"});
    let choice = |value: &str, checked: bool| json!({"type":"radio","name":"r","label":"R","value":value,"checked":checked});
    let send =
        |url: &str| json!({"type":"button","name":"b","label":"B","action":"submit","url":url});
    // Every value is compared with the options and the values before it.
    let options: Vec<_> = (0..40_000).map(|option| option.to_string()).collect();
    let mut values = options.clone();
    values.push("0".to_owned());
    let long_list = json!({"type":"list","name":"s","label":"S","multiple":true,"options":options,"values":values});
    let cases = [
        (vec![text.clone(), text.clone()], 1, "name"),
        (vec![choice("x", false), choice("x", false)], 1, "value"),
        (vec![choice("x", true), choice("y", true)], 1, "checked"),
        (vec![choice("Off", false)], 0, "value"),
        (
            vec![
                json!({"type":"radio","name":"a","label":"R","value":"x"}),
                text,
            ],
            1,
            "name",
        ),
        (
            vec![json!({"type":"select","name":"s","label":"S","options":[]})],
            0,
            "options",
        ),
        (
            vec![json!({"type":"select","name":"s","label":"S","options":["1"],"value":"2"})],
            0,
            "value",
        ),
        (
            vec![
                json!({"type":"list","name":"s","label":"S","options":["1","2"],"values":["1","2"]}),
            ],
            0,
            "values",
        ),
        (
            vec![json!({"type":"text","name":"s","label":"S","password":true,"multiline":true})],
            0,
            "multiline",
        ),
        (
            vec![json!({"type":"text","name":"s","label":"S","value":"long","maxLength":3})],
            0,
            "value",
        ),
        (
            vec![
                json!({"type":"button","name":"b","label":"B","action":"submit","url":"javascript:alert(1)"}),
            ],
            0,
            "url",
        ),
        (vec![send("https:///")], 0, "url"),
        (vec![send("https://?a=1")], 0, "url"),
        (vec![send("https://user@/form")], 0, "url"),
        (vec![send("https://:443/form")], 0, "url"),
        (vec![send("https:// /form")], 0, "url"),
        (vec![long_list], 0, "values[40000]"),
        (
            vec![
                json!({"type":"button","name":"b","label":"B","action":"reset","url":"https://example.com"}),
            ],
            0,
            "url",
        ),
    ];
    for (fields, index, property) in cases {
        let error = common::engine()
            .render(layout(&fields).to_string().as_str())
            .unwrap_err();
        common::assert_error(
            &error,
            ErrorCode::InvalidDocument,
            &format!("pages[0].children[{index}].field.{property}"),
        );
    }
}

#[test]
fn a_button_contains_neither_links_nor_fields() {
    let button = json!({"type":"button","name":"b","label":"B","action":"reset"});
    for (child, property) in [
        (json!({"t":"view","href":"https://example.com"}), "href"),
        (
            json!({"t":"view","field":{"type":"checkbox","name":"c","label":"C"}}),
            "field",
        ),
        (
            json!({"t":"text","text":["A ",{"t":"span","href":"https://example.com","text":"link"}]}),
            "text[1].href",
        ),
        (
            json!({"t":"text","text":[{"t":"span","text":[{"t":"span","href":"#a","text":"link"}]}]}),
            "text[0].text[0].href",
        ),
    ] {
        let mut input = layout(&[]);
        input["pages"][0]["children"] = json!([
            {"t":"view","field":button,"children":[{"t":"view","children":[child]}]}
        ]);
        let error = common::engine()
            .render(input.to_string().as_str())
            .unwrap_err();
        common::assert_error(
            &error,
            ErrorCode::InvalidDocument,
            &format!("pages[0].children[0].children[0].children[0].{property}"),
        );
    }
}

#[test]
fn standards_refuse_the_fields_of_the_layout() {
    for standard in ["pdf-a-2b", "pdf-ua-1"] {
        let mut input = layout(&[json!({"type":"checkbox","name":"c","label":"C"})]);
        input["standards"] = json!([standard]);
        let error = common::engine()
            .render(input.to_string().as_str())
            .unwrap_err();
        common::assert_error(
            &error,
            ErrorCode::StandardViolation,
            "pages[0].children[0].field",
        );
    }
}

#[test]
fn buttons_without_a_name_get_a_free_one() {
    let reset = json!({"type":"button","label":"Reset","action":"reset"});
    let pdf = render(&layout(&[
        reset.clone(),
        json!({"type":"text","name":"button-1","label":"Text"}),
        reset.clone(),
        json!({"type":"button","name":"button-3","label":"Named","action":"reset"}),
        reset.clone(),
    ]));
    let names = with_fields(&pdf, |name, _| name.to_owned());
    assert_eq!(
        names,
        ["button-2", "button-1", "button-4", "button-3", "button-5"]
    );
    // It is a form also if nothing else is a field.
    let pdf = render(&layout(&[reset]));
    let root = pdf.xref().get::<Dict>(pdf.xref().root_id()).unwrap();
    assert!(root.get::<Dict>(b"StructTreeRoot").is_some());
    let blank = json!({"type":"button","name":" ","label":"Reset","action":"reset"});
    let error = common::engine()
        .render(layout(&[blank]).to_string().as_str())
        .unwrap_err();
    common::assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].children[0].field.name",
    );
}

#[test]
fn a_group_of_choices_has_a_label_of_its_own() {
    let choice = |name: &str, value: &str, group: Option<&str>| {
        let mut field = json!({"type":"radio","name":name,"value":value,"label":value});
        if let Some(group) = group {
            field["groupLabel"] = json!(group);
        }
        field
    };
    let pdf = render(&layout(&[
        choice("delivery", "fast", None),
        choice("delivery", "slow", Some("How to deliver")),
        choice("floor", "1", None),
    ]));
    let labels = with_fields(&pdf, |_, field| {
        let choices: Vec<_> = dictionaries(field, b"Kids")
            .iter()
            .map(|widget| string(widget, b"TU"))
            .collect();
        (string(field, b"TU"), choices)
    });
    assert_eq!(
        labels,
        [
            (
                b"How to deliver".to_vec(),
                vec![b"fast".to_vec(), b"slow".to_vec()]
            ),
            (b"floor".to_vec(), vec![b"1".to_vec()]),
        ]
    );
    let error = common::engine()
        .render(
            layout(&[choice("floor", "1", Some(" "))])
                .to_string()
                .as_str(),
        )
        .unwrap_err();
    common::assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].children[0].field.groupLabel",
    );
}

#[test]
fn rows_of_a_field_with_a_single_line_have_no_effect() {
    let warnings = |field: Value| {
        let input = layout(&[field]).to_string();
        let result = common::engine().render_detailed(input.as_str()).unwrap();
        result
            .warnings
            .iter()
            .map(|warning| (warning.code(), warning.path().map(str::to_owned)))
            .collect::<Vec<_>>()
    };
    let field = json!({"type":"text","name":"a","label":"A","rows":2});
    assert_eq!(
        warnings(field.clone()),
        [(
            WarningCode::NoEffect,
            Some("pages[0].children[0]".to_owned())
        )]
    );
    let mut lines = field;
    lines["multiline"] = json!(true);
    assert_eq!(warnings(lines), []);
}
