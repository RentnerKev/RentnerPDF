//! Checks the fields of forms: their names, values and options.

use std::collections::{HashMap, HashSet};
use std::fmt::Display;

use crate::error::{Error, ErrorCode, invalid};
use crate::ir::{ButtonAction, ButtonField, Field, FieldOption, FormField, TextField, ViewNode};
use crate::limits::Limits;

/// The most lines or options a field can show at once.
const MAX_ROWS: u32 = 1_000;

/// The names of the fields of a document so far.
#[derive(Default)]
pub(super) struct FieldNames {
    owners: HashMap<String, Owner>,
    /// Whether there is a field, also one without a name.
    has_fields: bool,
}

enum Owner {
    Field,
    /// A group of choices.
    Radio {
        values: HashSet<String>,
        is_checked: bool,
    },
}

impl FieldNames {
    pub(super) fn is_empty(&self) -> bool {
        !self.has_fields
    }

    /// Checks `field` and that nothing else has its name.
    pub(super) fn add(
        &mut self,
        field: &Field,
        path: &dyn Display,
        limits: &Limits,
    ) -> Result<(), Error> {
        self.has_fields = true;
        if let Some(name) = field.name() {
            if name.trim().is_empty() || name.contains('.') || name.chars().any(char::is_control) {
                return Err(invalid(
                    "a form field needs a nonblank name without periods or control characters",
                    format!("{path}.name"),
                ));
            }
            self.register(name, field, path)?;
        }
        check_label(field.label(), &format_args!("{path}.label"))?;
        check_field(field, path, limits)
    }

    fn register(&mut self, name: &str, field: &Field, path: &dyn Display) -> Result<(), Error> {
        let Field::Radio(choice) = field else {
            if self.owners.insert(name.to_owned(), Owner::Field).is_some() {
                return Err(invalid(
                    format!("duplicate form field name \"{}\"", name.escape_debug()),
                    format!("{path}.name"),
                ));
            }
            return Ok(());
        };
        let group = self
            .owners
            .entry(name.to_owned())
            .or_insert_with(|| Owner::Radio {
                values: HashSet::new(),
                is_checked: false,
            });
        let Owner::Radio { values, is_checked } = group else {
            return Err(invalid(
                format!(
                    "duplicate form field name \"{}\"; only the choices of a radio group share a name",
                    name.escape_debug()
                ),
                format!("{path}.name"),
            ));
        };
        if !values.insert(choice.value.clone()) {
            return Err(invalid(
                format!(
                    "the radio group \"{}\" has two choices with the value \"{}\"",
                    name.escape_debug(),
                    choice.value.escape_debug()
                ),
                format!("{path}.value"),
            ));
        }
        if choice.checked && std::mem::replace(is_checked, true) {
            return Err(invalid(
                format!(
                    "the radio group \"{}\" has two selected choices",
                    name.escape_debug()
                ),
                format!("{path}.checked"),
            ));
        }
        Ok(())
    }
}

/// Checks the fields with a place on a page.
pub(super) fn check_form_fields(
    fields: &[FormField],
    names: &mut FieldNames,
    limits: &Limits,
) -> Result<(), Error> {
    for (index, FormField { field, page, rect }) in fields.iter().enumerate() {
        let path = &format_args!("formFields[{index}]");
        names.add(field, path, limits)?;
        if let Field::Text(TextField { rows: Some(_), .. }) = field {
            return Err(rows_of_placed(path));
        }
        if let Field::List(list) = field
            && list.rows.is_some()
        {
            return Err(rows_of_placed(path));
        }
        if *page == 0 {
            return Err(invalid(
                "physical page numbers start at 1",
                format!("{path}.page"),
            ));
        }
        if !(rect.x >= 0.0
            && rect.y >= 0.0
            && rect.width > 0.0
            && rect.height > 0.0
            && rect.x + rect.width > rect.x
            && rect.y + rect.height > rect.y)
        {
            return Err(invalid(
                "a field rectangle needs nonnegative coordinates and positive dimensions",
                format!("{path}.rect"),
            ));
        }
    }
    Ok(())
}

fn rows_of_placed(path: &dyn Display) -> Error {
    invalid(
        "`rows` is for fields in the layout; here, the rectangle sets the height",
        format!("{path}.rows"),
    )
}

/// Checks a view that is a field.
pub(super) fn check_view(
    view: &ViewNode,
    field: &Field,
    names: &mut FieldNames,
    path: &dyn Display,
    limits: &Limits,
) -> Result<(), Error> {
    names.add(field, &format_args!("{path}.field"), limits)?;
    if view.href.is_some() {
        return Err(invalid(
            "a form field cannot be a link",
            format!("{path}.href"),
        ));
    }
    if !view.notes.is_empty() {
        return Err(invalid(
            "a form field cannot have a note; put it next to the field",
            format!("{path}.notes"),
        ));
    }
    if !view.children.is_empty() && !matches!(field, Field::Button(_)) {
        return Err(invalid(
            "only a button can have content of its own",
            format!("{path}.children"),
        ));
    }
    Ok(())
}

/// Checks a view inside of a button, which is one thing to click.
pub(super) fn check_in_button(view: &ViewNode, path: &dyn Display) -> Result<(), Error> {
    let property = if view.field.is_some() {
        "field"
    } else if view.href.is_some() {
        "href"
    } else {
        return Ok(());
    };
    Err(content_of_button(property, path))
}

/// The error for something else to click inside of a button.
pub(super) fn content_of_button(property: &str, path: &dyn Display) -> Error {
    invalid(
        "a button cannot contain a link, a note or another form field",
        format!("{path}.{property}"),
    )
}

fn check_label(label: &str, path: &dyn Display) -> Result<(), Error> {
    if label.trim().is_empty() || label.chars().any(char::is_control) {
        return Err(invalid(
            "a form field needs an accessible label without control characters",
            path.to_string(),
        ));
    }
    Ok(())
}

fn check_field(field: &Field, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    match field {
        Field::Text(text) => check_text(text, path, limits),
        Field::Checkbox(_) => Ok(()),
        Field::Radio(choice) => {
            // `Off` is the state of a group without a choice.
            if choice.value.trim().is_empty() || choice.value == "Off" {
                return Err(invalid(
                    "a choice of a radio group needs a nonblank value other than \"Off\"",
                    format!("{path}.value"),
                ));
            }
            if let Some(label) = &choice.group_label {
                check_label(label, &format_args!("{path}.groupLabel"))?;
            }
            check_line(&choice.value, &format_args!("{path}.value"), limits)
        }
        Field::Select(select) => {
            let options = check_options(&select.options, path, limits)?;
            let Some(value) = &select.value else {
                return Ok(());
            };
            check_line(value, &format_args!("{path}.value"), limits)?;
            if select.editable {
                return Ok(());
            }
            check_selected(&options, value, &format_args!("{path}.value"))
        }
        Field::List(list) => {
            let options = check_options(&list.options, path, limits)?;
            check_rows(list.rows, path)?;
            let mut selected = HashSet::new();
            for (index, value) in list.values.iter().enumerate() {
                let path = &format_args!("{path}.values[{index}]");
                check_selected(&options, value, path)?;
                if !selected.insert(value) {
                    return Err(invalid("a value is selected twice", path.to_string()));
                }
            }
            if list.values.len() > 1 && !list.multiple {
                return Err(invalid(
                    "several selected options need `multiple`",
                    format!("{path}.values"),
                ));
            }
            Ok(())
        }
        Field::Button(button) => check_button(button, path, limits),
    }
}

fn check_text(text: &TextField, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    check_rows(text.rows, path)?;
    if text.password && text.multiline {
        return Err(invalid(
            "a password field has a single line",
            format!("{path}.multiline"),
        ));
    }
    let value_path = &format_args!("{path}.value");
    if text.multiline {
        check_length(&text.value, value_path, limits)?;
        if text
            .value
            .chars()
            .any(|character| character.is_control() && character != '\n')
        {
            return Err(invalid(
                "a text field value cannot contain control characters except line feeds",
                value_path.to_string(),
            ));
        }
    } else {
        check_line(&text.value, value_path, limits)?;
    }
    let Some(max_length) = text.max_length else {
        return Ok(());
    };
    if max_length == 0 || max_length > i32::MAX.unsigned_abs() {
        return Err(invalid(
            "the maximum length is at least 1",
            format!("{path}.maxLength"),
        ));
    }
    if text.value.chars().count() > max_length as usize {
        return Err(invalid(
            format!("the value is longer than the {max_length} characters of `maxLength`"),
            value_path.to_string(),
        ));
    }
    Ok(())
}

fn check_button(button: &ButtonField, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    let url_path = &format_args!("{path}.url");
    match (button.action, &button.url) {
        (ButtonAction::Reset, None) => Ok(()),
        (ButtonAction::Reset, Some(_)) => Err(invalid(
            "a reset button has no address; use the action \"submit\"",
            url_path.to_string(),
        )),
        (ButtonAction::Submit, None) => Err(invalid(
            "a submit button needs the address in `url`",
            url_path.to_string(),
        )),
        (ButtonAction::Submit, Some(url)) => {
            check_line(url, url_path, limits)?;
            if is_web_address(url) {
                Ok(())
            } else {
                Err(invalid(
                    "a form is submitted to a complete http or https address",
                    url_path.to_string(),
                ))
            }
        }
    }
}

/// Whether `url` has the scheme http or https and a host.
fn is_web_address(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !host.is_empty()
        && !host.starts_with(':')
        && !host.contains(char::is_whitespace)
}

fn check_rows(rows: Option<u32>, path: &dyn Display) -> Result<(), Error> {
    match rows {
        Some(rows) if !(1..=MAX_ROWS).contains(&rows) => Err(invalid(
            format!("a field shows 1 to {MAX_ROWS} rows"),
            format!("{path}.rows"),
        )),
        _ => Ok(()),
    }
}

/// Checks the options of a list and returns their values.
fn check_options<'a>(
    options: &'a [FieldOption],
    path: &dyn Display,
    limits: &Limits,
) -> Result<HashSet<&'a str>, Error> {
    if options.is_empty() {
        return Err(invalid(
            "a list needs at least one option",
            format!("{path}.options"),
        ));
    }
    let mut values = HashSet::with_capacity(options.len());
    for (index, option) in options.iter().enumerate() {
        let path = &format_args!("{path}.options[{index}]");
        check_line(option.value(), path, limits)?;
        check_line(option.label(), path, limits)?;
        if option.label().trim().is_empty() {
            return Err(invalid("an option needs a nonblank text", path.to_string()));
        }
        if !values.insert(option.value()) {
            return Err(invalid(
                format!(
                    "two options have the value \"{}\"",
                    option.value().escape_debug()
                ),
                path.to_string(),
            ));
        }
    }
    Ok(values)
}

fn check_selected(options: &HashSet<&str>, value: &str, path: &dyn Display) -> Result<(), Error> {
    if options.contains(value) {
        return Ok(());
    }
    Err(invalid(
        format!("no option has the value \"{}\"", value.escape_debug()),
        path.to_string(),
    ))
}

/// Checks a text of one line.
fn check_line(text: &str, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    check_length(text, path, limits)?;
    if text.chars().any(char::is_control) {
        return Err(invalid(
            "a value in a single line cannot contain control characters",
            path.to_string(),
        ));
    }
    Ok(())
}

fn check_length(text: &str, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    if text.len() > limits.max_text_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            "form field value exceeds the text byte limit",
        )
        .at(path.to_string()));
    }
    Ok(())
}
