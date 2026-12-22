//! Finding the elements of an invoice and turning them into located values.
//! Paths name elements by qualified names such as `ram:ID`, whose prefixes
//! the syntaxes define; the prefixes of the document do not matter.

use std::cell::Cell;

use crate::xml::{Document, Locations, Node};

use super::model::{
    AllowanceCharge, Amount, BinaryObject, Classification, Date, Identifier, ItemAttribute, Line,
    Location, Note, PaymentMeans, PrecedingInvoice, Profile, Quantity, SupportingDocument,
    TaxSubtotal, Value,
};

pub(super) const CII: &str = "urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100";
pub(super) const UBL_INVOICE: &str = "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2";
pub(super) const UBL_CREDIT_NOTE: &str =
    "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2";

pub(super) fn namespace(prefix: &str) -> Option<&'static str> {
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
pub(super) fn matches(node: Node<'_, '_>, step: &str) -> bool {
    // Most elements have another local name: compare it before the rest.
    // It is empty for other nodes, which have no namespace.
    step.strip_suffix(node.local_name())
        .and_then(|step| step.strip_suffix(':'))
        .is_some_and(|prefix| {
            let uri = node.tag_name().namespace();
            uri.is_some() && uri == namespace(prefix)
        })
}

/// The local name at the end of a path, such as `ID` of `ram:Party/ram:ID`.
pub(super) fn local_name(path: &str) -> &str {
    let separator = |byte: u8| byte == b'/' || byte == b':';
    let start = path.bytes().rposition(separator).map_or(0, |at| at + 1);
    path.get(start..).unwrap_or_default()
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

/// A part of the model that an element can repeat, with its size in bytes
/// on 64-bit targets: the budget of the model is the same on every target.
pub(super) trait Repeated {
    const BYTES: usize;
}

impl Repeated for Line {
    const BYTES: usize = 2944;
}

impl Repeated for AllowanceCharge {
    const BYTES: usize = 1104;
}

impl Repeated for TaxSubtotal {
    const BYTES: usize = 784;
}

impl Repeated for PaymentMeans {
    const BYTES: usize = 592;
}

impl Repeated for SupportingDocument {
    const BYTES: usize = 512;
}

impl Repeated for PrecedingInvoice {
    const BYTES: usize = 272;
}

impl Repeated for Classification {
    const BYTES: usize = 240;
}

impl Repeated for Note {
    const BYTES: usize = 192;
}

impl Repeated for ItemAttribute {
    const BYTES: usize = 192;
}

impl Repeated for Identifier {
    const BYTES: usize = 160;
}

/// What the locations of the values have as their path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Paths {
    /// The whole path.
    Full,
    /// Only `/@name` for an attribute, else nothing: the validation needs
    /// the paths of its findings alone and completes those by their line
    /// and column. The budget counts the whole path all the same.
    Deferred,
}

/// Turns elements into values with their locations.
pub(super) struct Reader {
    locations: Locations,
    paths: Paths,
    /// The bytes that the paths of the locations and the repeated parts of
    /// the model may still take. Each value repeats the names of its
    /// ancestors and each part has room for all of its values, so both can
    /// take far more than the XML: long names on many values, or many
    /// empty elements such as `<cac:InvoiceLine/>`.
    budget: Cell<usize>,
    /// True once the model did not fit the budget.
    exhausted: Cell<bool>,
}

impl Reader {
    /// A reader whose model takes at most `budget` bytes.
    pub(super) fn new(document: &Document<'_>, budget: usize, paths: Paths) -> Self {
        Self {
            locations: Locations::new(document),
            paths,
            budget: Cell::new(budget),
            exhausted: Cell::new(false),
        }
    }

    /// True if the model took more than the budget: the reading is incomplete.
    pub(super) fn exhausted(&self) -> bool {
        self.exhausted.get()
    }

    /// The lines, columns and paths of the elements, without a budget.
    pub(super) fn locations(&self) -> &Locations {
        &self.locations
    }

    /// Takes `bytes` of the budget, or nothing ever again once they do not
    /// fit.
    fn take(&self, bytes: usize) -> bool {
        let left = self.budget.get();
        if self.exhausted.get() || bytes > left {
            self.exhausted.set(true);
            return false;
        }
        self.budget.set(left - bytes);
        true
    }

    /// The elements of a repeated part of `bytes` each, as [`Repeated`]
    /// has them, or none beyond the budget: they count before any is read.
    pub(super) fn repeated<'a, 'input>(
        &self,
        elements: Vec<Node<'a, 'input>>,
        bytes: usize,
    ) -> Vec<Node<'a, 'input>> {
        if self.take(elements.len().saturating_mul(bytes)) {
            elements
        } else {
            Vec::new()
        }
    }

    /// The path of an element or of its attribute; empty beyond the budget.
    fn path(&self, element: Node<'_, '_>, attribute: Option<&str>) -> String {
        let suffix = attribute.map_or(0, |name| "/@".len() + name.len());
        let length = self.locations.path_len(element).saturating_add(suffix);
        let mut path = String::new();
        if !self.take(length) {
            return path;
        }
        match self.paths {
            Paths::Full => {
                path.reserve_exact(length);
                self.locations.write_path(element, &mut path);
            }
            Paths::Deferred => path.reserve_exact(suffix),
        }
        if let Some(name) = attribute {
            path.push_str("/@");
            path.push_str(name);
        }
        path
    }

    // Inlined into its many callers, it adds 2 KB to the WebAssembly module.
    #[inline(never)]
    pub(super) fn location(&self, element: Node<'_, '_>) -> Location {
        let (line, column) = self.locations.line_column(element);
        Location {
            line,
            column,
            path: self.path(element, None),
        }
    }

    /// The value of an element, or None without one.
    pub(super) fn value(&self, element: Option<Node<'_, '_>>) -> Option<Value> {
        element.map(|element| self.value_of(element))
    }

    fn value_of(&self, element: Node<'_, '_>) -> Value {
        let text = element.own_text().into_owned();
        Value {
            value: trim(&text).to_owned(),
            text,
            location: self.location(element),
        }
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
        let path = self.path(element, Some(attribute.name()));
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
        element.map(|element| self.identifier_of(element))
    }

    pub(super) fn identifier_of(&self, element: Node<'_, '_>) -> Identifier {
        Identifier {
            value: self.value_of(element),
            scheme: self.attribute(Some(element), "schemeID"),
        }
    }

    pub(super) fn classification_of(&self, element: Node<'_, '_>) -> Classification {
        Classification {
            value: self.value_of(element),
            scheme: self.attribute(Some(element), "listID"),
            scheme_version: self.attribute(Some(element), "listVersionID"),
        }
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

/// The specifications of XRechnung, its extension included.
const XRECHNUNG: [&str; 3] = [
    "urn:xoev-de:kosit:standard:xrechnung_",
    "urn:xeinkauf.de:kosit:xrechnung_",
    "urn:xeinkauf.de:kosit:extension:xrechnung_",
];

/// The profiles of Factur-X and ZUGFeRD 2.x by their specifications.
const FACTUR_X: [&str; 2] = ["urn:factur-x.eu:1p0:", "urn:zugferd.de:2p0:"];

/// True for the specification `family` of XRechnung with a version such as
/// `3.0`: numbers separated by dots, at least two of them.
fn is_xrechnung(part: &str, family: &str) -> bool {
    part.strip_prefix(family).is_some_and(|version| {
        let mut numbers = version.split('.');
        let all_digits = numbers
            .clone()
            .all(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
        all_digits && numbers.nth(1).is_some()
    })
}

/// The known profile that a specification identifier (BT-24) names, case
/// ignored. Each `#` adds a specification that the identifier conforms to;
/// the last one names the profile of Factur-X and ZUGFeRD.
pub(super) fn profile(specification_id: Option<&Value>) -> Option<Profile> {
    let id = specification_id
        .map_or("", |id| id.value.as_str())
        .to_ascii_lowercase();
    if id == "urn:cen.eu:en16931:2017" {
        return Some(Profile::En16931);
    }
    if id
        .split('#')
        .any(|part| XRECHNUNG.iter().any(|family| is_xrechnung(part, family)))
    {
        return Some(Profile::XRechnung);
    }
    let last = id.rsplit('#').next()?;
    match FACTUR_X
        .iter()
        .find_map(|family| last.strip_prefix(family))?
    {
        "minimum" => Some(Profile::Minimum),
        "basicwl" => Some(Profile::BasicWl),
        "basic" => Some(Profile::Basic),
        "extended" => Some(Profile::Extended),
        _ => None,
    }
}

/// The allowances and charges of `elements`, each in the order of the XML
/// and read at their exact size: a charge has the indicator at `path` true,
/// as xs:boolean writes it.
pub(super) fn split_charges(
    r: &Reader,
    elements: Vec<Node<'_, '_>>,
    path: &str,
    read: impl Fn(Node<'_, '_>) -> AllowanceCharge,
) -> (Vec<AllowanceCharge>, Vec<AllowanceCharge>) {
    let (allowances, charges): (Vec<_>, Vec<_>) = r
        .repeated(elements, AllowanceCharge::BYTES)
        .into_iter()
        .partition(|element| !has_value(*element, path, "true") && !has_value(*element, path, "1"));
    (
        allowances.into_iter().map(&read).collect(),
        charges.into_iter().map(&read).collect(),
    )
}
