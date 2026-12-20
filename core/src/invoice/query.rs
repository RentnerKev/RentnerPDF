//! Finding the elements of an invoice and turning them into located values.
//! Paths name elements by qualified names such as `ram:ID`, whose prefixes
//! the syntaxes define; the prefixes of the document do not matter.

use crate::xml::{Document, Locations, Node};

use super::model::{
    AllowanceCharge, Amount, BinaryObject, Classification, Date, Identifier, Location, Profile,
    Quantity, Value,
};

pub(super) const CII: &str = "urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100";
pub(super) const UBL_INVOICE: &str = "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2";
pub(super) const UBL_CREDIT_NOTE: &str =
    "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2";

fn namespace(prefix: &str) -> Option<&'static str> {
    Some(match prefix {
        "rsm" => CII,
        "ram" => {
            "urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100"
        }
        "udt" => "urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100",
        "qdt" => "urn:un:unece:uncefact:data:standard:QualifiedDataType:100",
        "cac" => "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2",
        "cbc" => "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2",
        _ => return None,
    })
}

/// True if `node` is an element of the qualified name `step`.
fn matches(node: Node<'_, '_>, step: &str) -> bool {
    if !node.is_element() {
        return false;
    }
    let Some((prefix, local)) = step.split_once(':') else {
        return false;
    };
    let name = node.tag_name();
    name.name() == local && name.namespace().is_some() && name.namespace() == namespace(prefix)
}

/// Element lookups along a path of qualified names separated by `/`.
pub(super) trait Query<'a, 'input>: Copy {
    fn element(self) -> Option<Node<'a, 'input>>;

    /// The first element along the path.
    fn first(self, path: &str) -> Option<Node<'a, 'input>> {
        path.split('/').try_fold(self.element()?, |element, step| {
            element.children().find(|child| matches(*child, step))
        })
    }

    /// Every child of the last name of the path in the first element along
    /// the rest of it.
    fn all(self, path: &str) -> Vec<Node<'a, 'input>> {
        let (container, last) = match path.rsplit_once('/') {
            Some((rest, last)) => (self.first(rest), last),
            None => (self.element(), path),
        };
        container.map_or_else(Vec::new, |container| {
            container
                .children()
                .filter(|child| matches(*child, last))
                .collect()
        })
    }
}

impl<'a, 'input> Query<'a, 'input> for Node<'a, 'input> {
    fn element(self) -> Option<Node<'a, 'input>> {
        Some(self)
    }
}

impl<'a, 'input> Query<'a, 'input> for Option<Node<'a, 'input>> {
    fn element(self) -> Option<Node<'a, 'input>> {
        self
    }
}

/// The first element along the path in any of the parents.
pub(super) fn first_in<'a, 'input>(
    parents: &[Node<'a, 'input>],
    path: &str,
) -> Option<Node<'a, 'input>> {
    parents.iter().find_map(|parent| parent.first(path))
}

fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r'])
}

/// True if the first element along the path has the value `expected`.
pub(super) fn has_value<'a, 'input: 'a>(
    parent: impl Query<'a, 'input>,
    path: &str,
    expected: &str,
) -> bool {
    parent
        .first(path)
        .is_some_and(|element| trim(&element.own_text()) == expected)
}

/// The value of an attribute without a prefix, without surrounding space.
pub(super) fn attribute_value<'a>(element: Option<Node<'a, '_>>, local: &str) -> Option<&'a str> {
    element?
        .attributes()
        .find(|attribute| attribute.namespace().is_none() && attribute.name() == local)
        .map(|attribute| trim(attribute.value()))
}

/// Turns elements into values with their locations.
pub(super) struct Reader {
    locations: Locations,
}

impl Reader {
    pub(super) fn new(document: &Document<'_>) -> Self {
        Self {
            locations: Locations::new(document),
        }
    }

    pub(super) fn location(&self, element: Node<'_, '_>) -> Location {
        let (line, column) = self.locations.line_column(element);
        Location {
            line,
            column,
            path: self.locations.path(element),
        }
    }

    /// The value of an element, or None without one.
    pub(super) fn value(&self, element: Option<Node<'_, '_>>) -> Option<Value> {
        let element = element?;
        let text = element.own_text().into_owned();
        Some(Value {
            value: trim(&text).to_owned(),
            text,
            location: self.location(element),
        })
    }

    /// The value of the first element along the path.
    pub(super) fn text<'a, 'input>(
        &self,
        parent: impl Query<'a, 'input>,
        path: &str,
    ) -> Option<Value>
    where
        'input: 'a,
    {
        self.value(parent.first(path))
    }

    /// The value of an attribute without a prefix.
    pub(super) fn attribute(&self, element: Option<Node<'_, '_>>, local: &str) -> Option<Value> {
        let element = element?;
        let attribute = element
            .attributes()
            .find(|attribute| attribute.namespace().is_none() && attribute.name() == local)?;
        let (line, column) = self.locations.line_column(element);
        let mut path = self.locations.path(element);
        path.push_str("/@");
        path.push_str(attribute.name());
        Some(Value {
            value: trim(attribute.value()).to_owned(),
            text: attribute.value().to_owned(),
            location: Location { line, column, path },
        })
    }

    pub(super) fn amount(&self, element: Option<Node<'_, '_>>) -> Option<Amount> {
        Some(Amount {
            value: self.value(element)?,
            currency: self.attribute(element, "currencyID"),
        })
    }

    pub(super) fn quantity(&self, element: Option<Node<'_, '_>>) -> Option<Quantity> {
        Some(Quantity {
            value: self.value(element)?,
            unit_code: self.attribute(element, "unitCode"),
        })
    }

    pub(super) fn identifier(&self, element: Option<Node<'_, '_>>) -> Option<Identifier> {
        Some(Identifier {
            value: self.value(element)?,
            scheme: self.attribute(element, "schemeID"),
        })
    }

    pub(super) fn classification(&self, element: Option<Node<'_, '_>>) -> Option<Classification> {
        Some(Classification {
            value: self.value(element)?,
            scheme: self.attribute(element, "listID"),
            scheme_version: self.attribute(element, "listVersionID"),
        })
    }

    pub(super) fn binary_object(&self, element: Option<Node<'_, '_>>) -> Option<BinaryObject> {
        Some(BinaryObject {
            value: self.value(element)?,
            mime_code: self.attribute(element, "mimeCode"),
            filename: self.attribute(element, "filename"),
        })
    }

    /// A date of UBL (YYYY-MM-DD) or of CII with its format code.
    pub(super) fn date(&self, element: Option<Node<'_, '_>>) -> Option<Date> {
        let mut value = self.value(element)?;
        let format = self.attribute(element, "format");
        // Format 102 of UN/CEFACT, which EN 16931 requires in CII, is YYYYMMDD.
        let digits = value.value.as_bytes();
        if format.as_ref().is_some_and(|format| format.value == "102")
            && digits.len() == 8
            && digits.iter().all(u8::is_ascii_digit)
        {
            let date = &value.value;
            value.value = format!("{}-{}-{}", &date[..4], &date[4..6], &date[6..]);
        }
        Some(Date { value, format })
    }
}

/// The known profile that a specification identifier (BT-24) names.
pub(super) fn profile(specification_id: Option<&Value>) -> Option<Profile> {
    let id = specification_id
        .map_or("", |id| id.value.as_str())
        .to_ascii_lowercase();
    if id.contains("xrechnung") {
        Some(Profile::XRechnung)
    } else if id.ends_with(":extended") {
        Some(Profile::Extended)
    } else if id.ends_with(":minimum") {
        Some(Profile::Minimum)
    } else if id.ends_with(":basicwl") || id.ends_with(":basic-wl") {
        Some(Profile::BasicWl)
    } else if id.ends_with(":basic") {
        Some(Profile::Basic)
    } else if id == "urn:cen.eu:en16931:2017" {
        Some(Profile::En16931)
    } else {
        None
    }
}

/// True for the indicator of a charge, as xs:boolean writes it.
fn is_charge(indicator: Option<&Value>) -> bool {
    indicator.is_some_and(|indicator| indicator.value == "true" || indicator.value == "1")
}

/// Allowances and charges apart, each in the order of the XML.
pub(super) fn split_charges(
    entries: Vec<AllowanceCharge>,
) -> (Vec<AllowanceCharge>, Vec<AllowanceCharge>) {
    entries
        .into_iter()
        .partition(|entry| !is_charge(entry.charge_indicator.as_ref()))
}
