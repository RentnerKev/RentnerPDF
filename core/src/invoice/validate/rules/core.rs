//! The core business rules of EN 16931 (BR-01 to BR-65) and the rules of
//! BR-CO that do not calculate. They check the XML, because the bindings
//! differ in detail: CII asks for a seller country code (BR-09) even
//! without an address, UBL only in one; some rules want an element, others
//! text in it. Each rule follows its binding as the CEN validation
//! artefacts 1.3.16 check it, including where they apply it: most rules
//! apply to an element wherever it occurs.
//!
//! BR-CO-05 to BR-CO-08 (reason codes and texts that mean the same) cannot
//! be checked by machine; the validation artefacts accept every invoice.

mod cii;
mod nodes;
mod ubl;

use cii::{CII, CII_LINE, cii};
use nodes::{any, anywhere, attribute, has_text, is, normalized, reach};
use ubl::{UBL, UBL_LINE, ubl};

use super::super::decimal::Decimal;
use super::super::finding::{Findings, Severity};
use super::{Context, compare_dates};
use crate::invoice::cii::price_of_line;
use crate::invoice::model::Syntax;
use crate::invoice::query::Query;
use crate::xml::Node;

/// Where a rule finds the elements it applies to. Paths are qualified
/// names separated by `/`; `|` separates alternatives of a step.
#[derive(Clone, Copy)]
enum Place {
    /// The root element.
    Root,
    /// The elements along a path from the root.
    Rooted(&'static str),
    /// Every element whose ancestors end in the path.
    Anywhere(&'static str),
    /// Like `Anywhere`, but not in a line: UBL applies the rules of the
    /// invoicing period to the periods of lines first.
    OutsideLines(&'static str),
}

/// Which of the elements of a place a rule applies to.
#[derive(Clone, Copy)]
enum Only {
    All,
    Allowances,
    Charges,
}

/// What each element of a rule must have.
#[derive(Clone, Copy)]
enum Test {
    /// An element along the path.
    Exists(&'static str),
    /// Text other than white space in an element along the path.
    Text(&'static str),
    /// The attribute in an element along the path; an empty path stands
    /// for the element itself.
    Attribute(&'static str, &'static str),
    /// An element along one of the paths.
    Any(&'static [&'static str]),
    /// An element along each of the paths.
    All(&'static [&'static str]),
}

/// A rule that requires something of every element it applies to.
struct Required {
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    only: Only,
    test: Test,
    /// What is missing, for the message.
    what: &'static str,
}

const fn required(
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    test: Test,
    what: &'static str,
) -> Required {
    Required {
        rule,
        fields,
        place,
        only: Only::All,
        test,
        what,
    }
}

const fn allowance(
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    test: Test,
    what: &'static str,
) -> Required {
    Required {
        only: Only::Allowances,
        ..required(rule, fields, place, test, what)
    }
}

const fn charge(
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    test: Test,
    what: &'static str,
) -> Required {
    Required {
        only: Only::Charges,
        ..required(rule, fields, place, test, what)
    }
}

const SELLER_ID_FIELDS: &[&str] = &["BT-29", "BT-30", "BT-31"];
const SELLER_ID_MESSAGE: &str = "Add a seller identifier (BT-29), legal registration identifier (BT-30) or VAT identifier (BT-31).";

fn passes(element: Node<'_, '_>, test: Test) -> bool {
    let exists = |path: &str| any(element, path, &mut |_| true);
    match test {
        Test::Exists(path) => exists(path),
        Test::Text(path) => any(element, path, &mut |found| has_text(found)),
        Test::Attribute(path, name) => {
            any(element, path, &mut |found| attribute(found, name).is_some())
        }
        Test::Any(paths) => paths.iter().any(|path| exists(path)),
        Test::All(paths) => paths.iter().all(|path| exists(path)),
    }
}

/// The lines of the invoice.
fn lines<'a, 'input>(context: &Context<'a, 'input>) -> Vec<Node<'a, 'input>> {
    match context.invoice.syntax {
        Syntax::Cii => anywhere(context.root, CII_LINE),
        Syntax::UblInvoice | Syntax::UblCreditNote => anywhere(context.root, UBL_LINE),
    }
}

fn is_line(node: Node<'_, '_>) -> bool {
    is(node, UBL_LINE)
}

/// True for an allowance (`false`) or charge (`true`) as the binding reads
/// the indicator: CII compares the text, UBL reads an `xs:boolean`.
fn has_indicator(syntax: Syntax, element: Node<'_, '_>, charge: bool) -> bool {
    match syntax {
        Syntax::Cii => reach(element, "ram:ChargeIndicator/udt:Indicator")
            .into_iter()
            .any(|indicator| indicator.own_text() == if charge { "true" } else { "false" }),
        Syntax::UblInvoice | Syntax::UblCreditNote => reach(element, "cbc:ChargeIndicator")
            .into_iter()
            .any(
                |indicator| match normalized(&indicator.own_text()).as_str() {
                    "true" | "1" => charge,
                    "false" | "0" => !charge,
                    _ => false,
                },
            ),
    }
}

fn elements<'a, 'input>(context: &Context<'a, 'input>, rule: &Required) -> Vec<Node<'a, 'input>> {
    let root = context.root;
    let found = match rule.place {
        Place::Root => vec![root],
        Place::Rooted(path) => reach(root, path),
        Place::Anywhere(path) => anywhere(root, path),
        Place::OutsideLines(path) => anywhere(root, path)
            .into_iter()
            .filter(|element| !element.parent().is_some_and(is_line))
            .collect(),
    };
    let syntax = context.invoice.syntax;
    match rule.only {
        Only::All => found,
        Only::Allowances | Only::Charges => {
            let charge = std::matches!(rule.only, Only::Charges);
            found
                .into_iter()
                .filter(|element| has_indicator(syntax, *element, charge))
                .collect()
        }
    }
}

fn check_required(context: &Context<'_, '_>, findings: &mut Findings<'_>, rules: &[Required]) {
    for rule in rules {
        for element in elements(context, rule) {
            if !passes(element, rule.test) {
                let message = format!("Add {}.", rule.what);
                report(
                    findings,
                    rule.rule,
                    Severity::Error,
                    rule.fields,
                    element,
                    &message,
                );
            }
        }
    }
}

/// Reports `rule` at `element` with `message`.
fn report(
    findings: &mut Findings<'_>,
    rule: &'static str,
    severity: Severity,
    fields: &'static [&'static str],
    element: Node<'_, '_>,
    message: &str,
) {
    findings.push_at(rule, severity, fields, element, None, message);
}

/// The texts of the elements along a path, as written.
fn texts(start: Option<Node<'_, '_>>, path: &str) -> Vec<String> {
    start.map_or_else(Vec::new, |start| {
        reach(start, path)
            .into_iter()
            .map(|element| element.own_text().into_owned())
            .collect()
    })
}

/// True if the lists share a text, as XPath compares sequences.
fn share(left: &[String], right: &[String]) -> bool {
    left.iter().any(|text| right.contains(text))
}

fn is_not_negative(price: &Node<'_, '_>) -> bool {
    Decimal::parse(&price.own_text()).is_some_and(|value| !value.is_negative())
}

/// BR-27 and BR-28: prices that are not negative. A missing net price
/// breaks BR-27 as well, as the comparison of nothing is false. Further
/// prices of a CII line with a type code do not count.
fn prices(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    for line in lines(context) {
        let (net, gross) = match context.invoice.syntax {
            Syntax::Cii => {
                let agreement = line.first("ram:SpecifiedLineTradeAgreement");
                let amounts = |name| {
                    price_of_line(agreement, name)
                        .map_or_else(Vec::new, |price| reach(price, "ram:ChargeAmount"))
                };
                (
                    amounts("ram:NetPriceProductTradePrice"),
                    amounts("ram:GrossPriceProductTradePrice"),
                )
            }
            Syntax::UblInvoice | Syntax::UblCreditNote => (
                reach(line, "cac:Price/cbc:PriceAmount"),
                reach(line, "cac:Price/cac:AllowanceCharge/cbc:BaseAmount"),
            ),
        };
        let prices = net;
        if !prices.iter().any(is_not_negative) {
            let message = "Give an item net price (BT-146) that is not negative.";
            let at = prices.first().copied().unwrap_or(line);
            report(findings, "BR-27", Severity::Error, &["BT-146"], at, message);
        }
        let prices = gross;
        if let Some(first) = prices.first()
            && !prices.iter().any(is_not_negative)
        {
            let message = "The item gross price (BT-148) must not be negative.";
            report(
                findings,
                "BR-28",
                Severity::Error,
                &["BT-148"],
                *first,
                message,
            );
        }
    }
}

/// The dates of format 102 along a path, as written.
fn dates_of_format_102(period: Node<'_, '_>, path: &str) -> Vec<String> {
    reach(period, path)
        .into_iter()
        .filter(|date| attribute(*date, "format") == Some("102"))
        .map(|date| date.own_text().into_owned())
        .collect()
}

/// True if a period ends before it starts, or if CII cannot tell because a
/// date is not of format 102. Without both dates nothing is wrong.
fn ends_before_start(syntax: Syntax, period: Node<'_, '_>) -> bool {
    match syntax {
        Syntax::Cii => {
            if reach(period, "ram:StartDateTime").is_empty()
                || reach(period, "ram:EndDateTime").is_empty()
            {
                return false;
            }
            let starts = dates_of_format_102(period, "ram:StartDateTime/udt:DateTimeString");
            let ends = dates_of_format_102(period, "ram:EndDateTime/udt:DateTimeString");
            !ends
                .iter()
                .any(|end| starts.iter().any(|start| end >= start))
        }
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            let date = |path: &str| {
                reach(period, path)
                    .first()
                    .map(|date| normalized(&date.own_text()))
            };
            match (date("cbc:StartDate"), date("cbc:EndDate")) {
                (Some(start), Some(end)) => compare_dates(&end, &start).is_lt(),
                _ => false,
            }
        }
    }
}

/// BR-29 and BR-30: periods that do not end before they start.
fn periods(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let syntax = context.invoice.syntax;
    let root = context.root;
    let (document, line) = match syntax {
        Syntax::Cii => (
            anywhere(
                root,
                "ram:ApplicableHeaderTradeSettlement/ram:BillingSpecifiedPeriod",
            ),
            anywhere(
                root,
                "ram:SpecifiedLineTradeSettlement/ram:BillingSpecifiedPeriod",
            ),
        ),
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            let (line, document) = anywhere(root, "cac:InvoicePeriod")
                .into_iter()
                .partition(|period| period.parent().is_some_and(is_line));
            (document, line)
        }
    };
    for period in document {
        if ends_before_start(syntax, period) {
            let message = "The invoicing period ends (BT-74) before it starts (BT-73).";
            report(
                findings,
                "BR-29",
                Severity::Error,
                &["BT-73", "BT-74"],
                period,
                message,
            );
        }
    }
    for period in line {
        if ends_before_start(syntax, period) {
            let message = "The invoice line period ends (BT-135) before it starts (BT-134).";
            report(
                findings,
                "BR-30",
                Severity::Error,
                &["BT-134", "BT-135"],
                period,
                message,
            );
        }
    }
}

/// True if the payee shares no text of the paths with the seller.
fn differs(payee: Node<'_, '_>, seller: Option<Node<'_, '_>>, paths: &[&str]) -> bool {
    paths
        .iter()
        .all(|path| !share(&texts(Some(payee), path), &texts(seller, path)))
}

/// BR-17: a payee other than the seller has a name.
fn payee(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let message = "Add the payee name (BT-59), and name a payee only when it is not the seller.";
    let (payees, name, paths): (_, &str, &[&str]) = match context.invoice.syntax {
        Syntax::Cii => (
            anywhere(context.root, "ram:PayeeTradeParty"),
            "ram:Name",
            &[
                "ram:Name",
                "ram:ID",
                "ram:SpecifiedLegalOrganization/ram:ID",
            ],
        ),
        Syntax::UblInvoice | Syntax::UblCreditNote => (
            anywhere(context.root, "cac:PayeeParty"),
            "cac:PartyName/cbc:Name",
            &["cac:PartyName/cbc:Name", "cac:PartyIdentification/cbc:ID"],
        ),
    };
    for payee in payees {
        let seller = match context.invoice.syntax {
            Syntax::Cii => payee
                .parent()
                .and_then(|settlement| settlement.parent())
                .first("ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty"),
            Syntax::UblInvoice | Syntax::UblCreditNote => payee
                .parent()
                .first("cac:AccountingSupplierParty/cac:Party"),
        };
        let named = !reach(payee, name).is_empty();
        if !named || !differs(payee, seller, paths) {
            report(
                findings,
                "BR-17",
                Severity::Error,
                &["BT-59"],
                payee,
                message,
            );
        }
    }
}

/// True if a tax of the binding is VAT: CII by its type code, UBL by its
/// tax scheme, case ignored. Only ASCII letters turn into `VAT` in upper
/// case, so ASCII case folding compares as `upper-case` does.
fn is_vat(syntax: Syntax, tax: Node<'_, '_>) -> bool {
    match syntax {
        Syntax::Cii => reach(tax, "ram:TypeCode")
            .first()
            .is_some_and(|code| code.own_text().eq_ignore_ascii_case("VAT")),
        Syntax::UblInvoice | Syntax::UblCreditNote => reach(tax, "cac:TaxScheme/cbc:ID")
            .into_iter()
            .any(|id| normalized(&id.own_text()).eq_ignore_ascii_case("VAT")),
    }
}

/// The VAT taxes along a path from `element`.
fn vat_taxes<'a, 'input>(
    syntax: Syntax,
    element: Node<'a, 'input>,
    path: &str,
) -> Vec<Node<'a, 'input>> {
    reach(element, path)
        .into_iter()
        .filter(|tax| is_vat(syntax, *tax))
        .collect()
}

/// The element of the VAT category code in a tax of the binding.
fn category_code(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Cii => "ram:CategoryCode",
        Syntax::UblInvoice | Syntax::UblCreditNote => "cbc:ID",
    }
}

fn has_category(syntax: Syntax, taxes: &[Node<'_, '_>]) -> bool {
    taxes
        .iter()
        .any(|tax| !reach(*tax, category_code(syntax)).is_empty())
}

/// True if a VAT tax is of the category O, not subject to VAT.
fn is_not_subject(syntax: Syntax, tax: Node<'_, '_>) -> bool {
    match syntax {
        Syntax::Cii => texts(Some(tax), "ram:CategoryCode")
            .iter()
            .any(|code| code == "O"),
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            normalized(&texts(Some(tax), "cbc:ID").concat()) == "O"
        }
    }
}

/// BR-32, BR-37, BR-47, BR-48 and BR-CO-04: VAT categories and rates.
fn categories(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let syntax = context.invoice.syntax;
    let root = context.root;
    let (allowances, charge_tax, line_tax, breakdown, breakdown_tax, rate) = match syntax {
        Syntax::Cii => (
            anywhere(
                root,
                "ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge",
            ),
            "ram:CategoryTradeTax",
            "ram:SpecifiedLineTradeSettlement/ram:ApplicableTradeTax",
            "ram:ApplicableHeaderTradeSettlement/ram:ApplicableTradeTax",
            "",
            "ram:RateApplicablePercent",
        ),
        Syntax::UblInvoice | Syntax::UblCreditNote => (
            reach(root, "cac:AllowanceCharge"),
            "cac:TaxCategory",
            "cac:Item/cac:ClassifiedTaxCategory",
            "cac:TaxTotal/cac:TaxSubtotal",
            "cac:TaxCategory",
            "cbc:Percent",
        ),
    };
    for element in allowances {
        if has_category(syntax, &vat_taxes(syntax, element, charge_tax)) {
            continue;
        }
        if has_indicator(syntax, element, false) {
            let message = "Add the VAT category code (BT-95) of the document level allowance.";
            report(
                findings,
                "BR-32",
                Severity::Error,
                &["BT-95"],
                element,
                message,
            );
        } else if has_indicator(syntax, element, true) {
            let message = "Add the VAT category code (BT-102) of the document level charge.";
            report(
                findings,
                "BR-37",
                Severity::Error,
                &["BT-102"],
                element,
                message,
            );
        }
    }
    for line in lines(context) {
        if !has_category(syntax, &vat_taxes(syntax, line, line_tax)) {
            let message = "Add the VAT category code (BT-151) of the invoiced item.";
            report(
                findings,
                "BR-CO-04",
                Severity::Error,
                &["BT-151"],
                line,
                message,
            );
        }
    }
    for subtotal in anywhere(root, breakdown) {
        let taxes = vat_taxes(syntax, subtotal, breakdown_tax);
        if !has_category(syntax, &taxes) {
            let message = "Add the VAT category code (BT-118) of the VAT breakdown.";
            report(
                findings,
                "BR-47",
                Severity::Error,
                &["BT-118"],
                subtotal,
                message,
            );
        }
        let has_rate = taxes.iter().any(|tax| !reach(*tax, rate).is_empty());
        if !has_rate && !taxes.iter().any(|tax| is_not_subject(syntax, *tax)) {
            let message = "Add the VAT category rate (BT-119) of the VAT breakdown; only the category O (not subject to VAT) has none.";
            report(
                findings,
                "BR-48",
                Severity::Error,
                &["BT-119"],
                subtotal,
                message,
            );
        }
    }
}

/// BR-51: at most the last digits of a card number, ten characters.
fn card_number(findings: &mut Findings<'_>, number: Node<'_, '_>, severity: Severity) {
    if normalized(&number.own_text()).chars().count() > 10 {
        let message = "Give only the last four to six digits of the card number (BT-87), never the full number.";
        report(findings, "BR-51", severity, &["BT-87"], number, message);
    }
}

/// True if the element has a child along `path` whose text is one of
/// `values`, as written.
fn has_code(element: Node<'_, '_>, path: &str, values: &[&str]) -> bool {
    texts(Some(element), path)
        .iter()
        .any(|text| values.contains(&text.as_str()))
}

/// True if the scheme identifier of the attribute is missing or blank.
fn lacks_scheme(element: Node<'_, '_>, name: &str) -> bool {
    attribute(element, name).is_none_or(|scheme| normalized(scheme).is_empty())
}

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    match context.invoice.syntax {
        Syntax::Cii => {
            check_required(context, findings, CII);
            cii(context, findings);
        }
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            check_required(context, findings, UBL);
            ubl(context, findings);
        }
    }
    prices(context, findings);
    periods(context, findings);
    payee(context, findings);
    categories(context, findings);
}
