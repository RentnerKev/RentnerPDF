//! The rules of PEPPOL BIS Billing 3.0 that XRechnung 3.0.2 applies
//! (PEPPOL-EN16931-R). Calculations allow a difference of 0.02, or of 0.5
//! for the Hungarian forint. Like KoSIT, an allowance or charge with only
//! one of base amount and percentage gets no check of its amount and
//! indicator.

use crate::invoice::validate::decimal::Decimal;
use crate::invoice::validate::rules::compare_dates;
use crate::xml::Node;

use super::formats::normalize;
use super::{
    CAC, CBC, Findings, Query, Rule, Xml, error, exists, has_text, named, normalized, select,
    warning,
};

const R001: Rule = error(
    "PEPPOL-EN16931-R001",
    &["BT-23"],
    "Add the business process type (BT-23).",
);
const R005: Rule = error(
    "PEPPOL-EN16931-R005",
    &["BT-6"],
    "Leave out the VAT accounting currency (BT-6) when it is the invoice currency (BT-5).",
);
const R008: Rule = error(
    "PEPPOL-EN16931-R008",
    &[],
    "Remove the empty element or give it a value.",
);
const R010: Rule = error(
    "PEPPOL-EN16931-R010",
    &["BT-49"],
    "Add the buyer electronic address (BT-49).",
);
const R020: Rule = error(
    "PEPPOL-EN16931-R020",
    &["BT-34"],
    "Add the seller electronic address (BT-34).",
);
const R040: Rule = error(
    "PEPPOL-EN16931-R040",
    &["BT-92", "BT-99", "BT-136", "BT-141"],
    "Make the allowance or charge amount its base amount times its percentage divided by 100.",
);
const R041: Rule = error(
    "PEPPOL-EN16931-R041",
    &["BT-93", "BT-100", "BT-137", "BT-142"],
    "Add the base amount to the allowance or charge with a percentage.",
);
const R042: Rule = error(
    "PEPPOL-EN16931-R042",
    &["BT-94", "BT-101", "BT-138", "BT-143"],
    "Add the percentage to the allowance or charge with a base amount.",
);
const INDICATOR: &str = "Write the charge indicator as true or false.";
const R043: Rule = error("PEPPOL-EN16931-R043", &[], INDICATOR);
const R043_1: Rule = error("PEPPOL-EN16931-R043-1", &[], INDICATOR);
const R043_2: Rule = error("PEPPOL-EN16931-R043-2", &[], INDICATOR);
const R044: Rule = error(
    "PEPPOL-EN16931-R044",
    &["BT-147"],
    "Give the item price discount (BT-147) as an allowance, with the charge indicator false.",
);
const R046: Rule = error(
    "PEPPOL-EN16931-R046",
    &["BT-146", "BT-147", "BT-148"],
    "Make the item net price (BT-146) the gross price (BT-148) minus the price discount (BT-147).",
);
const R053: Rule = error(
    "PEPPOL-EN16931-R053",
    &["BT-110"],
    "Give the invoice total VAT amount (BT-110) once, in the invoice currency.",
);
const R054: Rule = error(
    "PEPPOL-EN16931-R054",
    &["BT-111"],
    "Give the total VAT amount in accounting currency (BT-111) once if there is a VAT accounting currency (BT-6), else not at all.",
);
const R055: Rule = error(
    "PEPPOL-EN16931-R055",
    &["BT-110", "BT-111"],
    "Give both total VAT amounts (BT-110, BT-111) the same sign.",
);
const R061: Rule = error(
    "PEPPOL-EN16931-R061",
    &["BT-89"],
    "Add the mandate reference (BT-89) for direct debit.",
);
const R101: Rule = error(
    "PEPPOL-EN16931-R101",
    &["BT-128"],
    "Use the document type code 130 for the line object identifier (BT-128).",
);
const R110: Rule = error(
    "PEPPOL-EN16931-R110",
    &["BT-134"],
    "Start the line period (BT-134) on or after the start of the invoicing period (BT-73).",
);
const R111: Rule = error(
    "PEPPOL-EN16931-R111",
    &["BT-135"],
    "End the line period (BT-135) on or before the end of the invoicing period (BT-74).",
);
const R120: Rule = warning(
    "PEPPOL-EN16931-R120",
    &["BT-131"],
    "Make the line net amount (BT-131) the quantity times the net price per base quantity, plus line charges, minus line allowances.",
);
const R121: Rule = error(
    "PEPPOL-EN16931-R121",
    &["BT-149"],
    "Give the item price base quantity (BT-149) above zero.",
);
const R130: Rule = error(
    "PEPPOL-EN16931-R130",
    &["BT-150"],
    "Give the price base quantity the unit (BT-150) of the invoiced quantity (BT-130).",
);

const NET_PRICE: &str = "ram:SpecifiedLineTradeAgreement/ram:NetPriceProductTradePrice";
const GROSS_PRICE: &str = "ram:SpecifiedLineTradeAgreement/ram:GrossPriceProductTradePrice";

fn decimal(node: Node<'_, '_>) -> Option<Decimal> {
    Decimal::parse(&node.own_text())
}

/// The value of the first element along the path, `default` without one.
/// Numbers that do not parse are schema errors, which end KoSIT's check.
fn value_or(from: Node<'_, '_>, path: &str, default: Decimal) -> Option<Decimal> {
    from.first(path).map_or(Some(default), decimal)
}

pub(super) fn check(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    let p = |cii, ubl| xml.pick(cii, ubl);
    let context = if xml.cii {
        xml.root.first("rsm:ExchangedDocumentContext")
    } else {
        Some(xml.root)
    };
    if let Some(context) = context
        && !exists(
            Some(context),
            p(
                "ram:BusinessProcessSpecifiedDocumentContextParameter/ram:ID",
                "cbc:ProfileID",
            ),
        )
    {
        R001.at(findings, context);
    }
    vat_totals(xml, findings);
    for (cii, ubl, rule) in [
        (
            "ram:BuyerTradeParty",
            "cac:AccountingCustomerParty/cac:Party",
            &R010,
        ),
        (
            "ram:SellerTradeParty",
            "cac:AccountingSupplierParty/cac:Party",
            &R020,
        ),
    ] {
        for party in select(xml.agreement, p(cii, ubl)) {
            if !exists(
                Some(party),
                p("ram:URIUniversalCommunication/ram:URIID", "cbc:EndpointID"),
            ) {
                rule.at(findings, party);
            }
        }
    }
    let slack = if xml
        .settlement
        .first(p("ram:InvoiceCurrencyCode", "cbc:DocumentCurrencyCode"))
        .is_some_and(|code| code.own_text() == "HUF")
    {
        Decimal::integer(5).shifted_right(1)
    } else {
        Decimal::integer(2).shifted_right(2)
    };
    allowances(xml, slack, findings);
    let invoice_mandate = exists(
        xml.settlement,
        "ram:SpecifiedTradePaymentTerms/ram:DirectDebitMandateID",
    );
    for means in select(
        xml.settlement,
        p(
            "ram:SpecifiedTradeSettlementPaymentMeans",
            "cac:PaymentMeans",
        ),
    ) {
        let mandate = if xml.cii {
            invoice_mandate
        } else {
            exists(Some(means), "cac:PaymentMandate/cbc:ID")
        };
        let code = normalized(Some(means), p("ram:TypeCode", "cbc:PaymentMeansCode"));
        if matches!(code.as_str(), "49" | "59") && !mandate {
            R061.at(findings, means);
        }
    }
    for line in &xml.lines {
        self::line(xml, *line, slack, findings);
    }
    empty_elements(xml, findings);
}

/// R005 and R053 to R055 on the VAT totals and the VAT accounting
/// currency. The currencies of the amounts compare exactly with the codes
/// in CII and with the normalized codes in UBL; zero counts as negative in
/// UBL only.
fn vat_totals(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    let Some(settlement) = xml.settlement else {
        return;
    };
    let p = |cii, ubl| xml.pick(cii, ubl);
    let currency = settlement.first(p("ram:InvoiceCurrencyCode", "cbc:DocumentCurrencyCode"));
    let tax_currency = settlement.first(p("ram:TaxCurrencyCode", "cbc:TaxCurrencyCode"));
    let text = |node: Option<Node<'_, '_>>| {
        node.map_or_else(String::new, |node| normalize(&node.own_text()))
    };
    if let Some(tax) = tax_currency
        && text(tax_currency) == text(currency)
    {
        R005.at(findings, tax);
    }
    let code = |node: Option<Node<'_, '_>>| {
        node.map(|node| {
            if xml.cii {
                node.own_text().into_owned()
            } else {
                text(Some(node))
            }
        })
    };
    let (currency, tax_code) = (code(currency), code(tax_currency));
    let amounts = select(
        Some(settlement),
        p(
            "ram:SpecifiedTradeSettlementHeaderMonetarySummation/ram:TaxTotalAmount",
            "cac:TaxTotal/cbc:TaxAmount",
        ),
    );
    let in_currency = |code: &Option<String>| -> Vec<Decimal> {
        amounts
            .iter()
            .filter(|amount| code.is_some() && amount.attribute("currencyID") == code.as_deref())
            .filter_map(|amount| decimal(*amount))
            .collect()
    };
    let (in_invoice, in_tax) = (in_currency(&currency), in_currency(&tax_code));
    let (single, others) = if xml.cii {
        let others = amounts
            .iter()
            .filter(|amount| {
                matches!((amount.attribute("currencyID"), &currency),
                    (Some(id), Some(code)) if id != code.as_str())
            })
            .count();
        (in_invoice.len() <= 1, others)
    } else {
        let totals = settlement.all("cac:TaxTotal");
        let with_breakdown = totals
            .iter()
            .filter(|total| total.first("cac:TaxSubtotal").is_some())
            .count();
        (with_breakdown == 1, totals.len() - with_breakdown)
    };
    if !single {
        R053.at(findings, settlement);
    }
    if others != usize::from(tax_currency.is_some()) {
        R054.at(findings, settlement);
    }
    let negative = |values: &[Decimal]| {
        values
            .iter()
            .any(|value| value.is_negative() || (!xml.cii && value.is_zero()))
    };
    let positive = |values: &[Decimal]| values.iter().any(|value| !value.is_negative());
    let same_sign = (negative(&in_tax) && negative(&in_invoice))
        || (positive(&in_tax) && positive(&in_invoice));
    // CII compares only with a total in the invoice currency.
    if tax_currency.is_some() && (!xml.cii || !in_invoice.is_empty()) && !same_sign {
        R055.at(findings, settlement);
    }
}

/// R040 to R043 on the allowances and charges of the document and the
/// lines, and in CII on the price discounts.
fn allowances(xml: &Xml<'_, '_>, slack: Decimal, findings: &mut Findings<'_>) {
    let p = |cii, ubl| xml.pick(cii, ubl);
    let line_path = p(
        "ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge",
        "cac:AllowanceCharge",
    );
    let mut charges = select(
        xml.settlement,
        p("ram:SpecifiedTradeAllowanceCharge", "cac:AllowanceCharge"),
    );
    charges.extend(
        xml.lines
            .iter()
            .flat_map(|line| select(Some(*line), line_path)),
    );
    let indicator = p("ram:ChargeIndicator/udt:Indicator", "cbc:ChargeIndicator");
    let valid_indicator = |charge: Node<'_, '_>| {
        matches!(
            normalized(Some(charge), indicator).as_str(),
            "true" | "false"
        )
    };
    for charge in charges {
        let percent = charge.first(p("ram:CalculationPercent", "cbc:MultiplierFactorNumeric"));
        let base = charge.first(p("ram:BasisAmount", "cbc:BaseAmount"));
        match (percent, base) {
            (Some(_), None) => R041.at(findings, charge),
            (None, Some(_)) => R042.at(findings, charge),
            _ => {
                if let (Some(percent), Some(base)) = (percent, base)
                    && let (Some(amount), Some(percent), Some(base)) = (
                        value_or(charge, p("ram:ActualAmount", "cbc:Amount"), Decimal::ZERO),
                        decimal(percent),
                        decimal(base),
                    )
                    && base
                        .checked_mul(percent)
                        .is_none_or(|expected| !within(amount, expected.shifted_right(2), slack))
                {
                    R040.at(findings, charge);
                }
                if !valid_indicator(charge) {
                    if xml.cii { &R043_1 } else { &R043 }.at(findings, charge);
                }
            }
        }
    }
    if xml.cii {
        for line in &xml.lines {
            for price in [GROSS_PRICE, NET_PRICE] {
                for discount in select(Some(*line), price)
                    .into_iter()
                    .flat_map(|price| price.all("ram:AppliedTradeAllowanceCharge"))
                {
                    if !valid_indicator(discount) {
                        R043_2.at(findings, discount);
                    }
                }
            }
        }
    }
}

/// True if two amounts differ by no more than the slack.
fn within(left: Decimal, right: Decimal, slack: Decimal) -> bool {
    left.checked_sub(right)
        .is_some_and(|difference| difference.abs() <= slack)
}

/// The rules on an invoice line.
fn line(xml: &Xml<'_, '_>, line: Node<'_, '_>, slack: Decimal, findings: &mut Findings<'_>) {
    let p = |cii, ubl| xml.pick(cii, ubl);
    let documents = select(
        Some(line),
        p(
            "ram:SpecifiedLineTradeSettlement/ram:AdditionalReferencedDocument",
            "cac:DocumentReference",
        ),
    );
    let type_code = p("ram:TypeCode", "cbc:DocumentTypeCode");
    if !documents.is_empty()
        && !documents
            .iter()
            .any(|document| has_text(Some(*document), type_code, "130"))
    {
        R101.at(findings, line);
    }
    period(xml, line, false, findings);
    period(xml, line, true, findings);
    if net_amount_differs(xml, line, slack) != Some(false) {
        R120.at(findings, line);
    }
    let prices = if xml.cii {
        select(Some(line), NET_PRICE)
            .into_iter()
            .chain(select(Some(line), GROSS_PRICE))
            .collect()
    } else {
        line.all("cac:Price")
    };
    let quantity = line.first(xml.quantity);
    for base in prices
        .into_iter()
        .flat_map(|price| price.all(p("ram:BasisQuantity", "cbc:BaseQuantity")))
    {
        if decimal(base).is_some_and(|value| value <= Decimal::ZERO) {
            R121.at(findings, base);
        }
        // CII needs the unit of the billed quantity even without one.
        if let Some(unit) = base.attribute("unitCode")
            && (xml.cii || quantity.is_some())
            && quantity.and_then(|quantity| quantity.attribute("unitCode")) != Some(unit)
        {
            R130.at(findings, base);
        }
    }
    if xml.cii {
        if let Some(gross) = line.first(GROSS_PRICE) {
            let discounts = gross.all("ram:AppliedTradeAllowanceCharge");
            if exists(
                Some(gross),
                "ram:AppliedTradeAllowanceCharge/ram:ActualAmount",
            ) && !has_text(
                Some(gross),
                "ram:AppliedTradeAllowanceCharge/ram:ChargeIndicator/udt:Indicator",
                "false",
            ) {
                R044.at(findings, gross);
            }
            if let Some(gross_price) = gross.first("ram:ChargeAmount") {
                let discount = discounts
                    .iter()
                    .find_map(|discount| discount.first("ram:ActualAmount"))
                    .map_or(Some(Decimal::ZERO), decimal);
                let net = line.first(NET_PRICE).first("ram:ChargeAmount");
                check_net_price(findings, gross, net, decimal(gross_price), discount);
            }
        }
        return;
    }
    for discount in select(Some(line), "cac:Price/cac:AllowanceCharge") {
        if normalized(Some(discount), "cbc:ChargeIndicator") != "false" {
            R044.at(findings, discount);
        }
        if let Some(base) = discount.first("cbc:BaseAmount") {
            let amount = discount.first("cbc:Amount").and_then(decimal);
            let net = line.first("cac:Price/cbc:PriceAmount");
            check_net_price(findings, discount, net, decimal(base), amount);
        }
    }
}

/// R046: the net price must be the gross price minus the discount; a
/// missing net price or discount amount breaks it.
fn check_net_price(
    findings: &mut Findings<'_>,
    at: Node<'_, '_>,
    net: Option<Node<'_, '_>>,
    gross: Option<Decimal>,
    discount: Option<Decimal>,
) {
    let expected = gross
        .zip(discount)
        .and_then(|(gross, discount)| gross.checked_sub(discount));
    if net.and_then(decimal) != expected || expected.is_none() {
        R046.at(findings, at);
    }
}

/// R110 or R111: the start or end of the line period against the
/// invoicing period. CII compares the date texts as KoSIT does, without
/// normalizing them; UBL compares the trimmed date texts, which order like
/// the dates but leave time zones out.
fn period(xml: &Xml<'_, '_>, line: Node<'_, '_>, end: bool, findings: &mut Findings<'_>) {
    let (cii, ubl, rule) = if end {
        (
            "ram:BillingSpecifiedPeriod/ram:EndDateTime",
            "cac:InvoicePeriod/cbc:EndDate",
            &R111,
        )
    } else {
        (
            "ram:BillingSpecifiedPeriod/ram:StartDateTime",
            "cac:InvoicePeriod/cbc:StartDate",
            &R110,
        )
    };
    let dates = |nodes: Vec<Node<'_, '_>>| -> Vec<String> {
        if xml.cii {
            nodes
                .iter()
                .flat_map(|node| node.all("udt:DateTimeString"))
                .map(|date| date.own_text().into_owned())
                .collect()
        } else {
            nodes
                .iter()
                .map(|date| date.own_text().trim_ascii().to_owned())
                .collect()
        }
    };
    let invoice = select(xml.settlement, xml.pick(cii, ubl));
    if invoice.is_empty() {
        return;
    }
    let invoice = dates(invoice);
    let settlement = if xml.cii {
        line.first("ram:SpecifiedLineTradeSettlement")
    } else {
        Some(line)
    };
    for date in select(settlement, xml.pick(cii, ubl)) {
        let own = dates(vec![date]);
        // CII compares the text of the dates, UBL their values.
        let inside = own.iter().any(|own| {
            invoice.iter().any(|invoice| {
                let order = if xml.cii {
                    own.cmp(invoice)
                } else {
                    compare_dates(own, invoice)
                };
                if end { order.is_le() } else { order.is_ge() }
            })
        });
        if !inside {
            rule.at(findings, date);
        }
    }
}

/// R120: Some(true) if the line net amount differs from the quantity
/// times the net price per base quantity plus charges minus allowances by
/// more than the slack, None if a number does not parse or a result has
/// more digits than a decimal keeps; the rule fails then. The comparison
/// multiplies instead of dividing by the base quantity, which KoSIT cuts
/// after 18 decimals.
fn net_amount_differs(xml: &Xml<'_, '_>, line: Node<'_, '_>, slack: Decimal) -> Option<bool> {
    let p = |cii, ubl| xml.pick(cii, ubl);
    let one = Decimal::integer(1);
    let net = value_or(
        line,
        p(
            "ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeSettlementLineMonetarySummation/ram:LineTotalAmount",
            "cbc:LineExtensionAmount",
        ),
        Decimal::ZERO,
    )?;
    let quantity = value_or(line, xml.quantity, one)?;
    let price = value_or(
        line,
        p(
            "ram:SpecifiedLineTradeAgreement/ram:NetPriceProductTradePrice/ram:ChargeAmount",
            "cac:Price/cbc:PriceAmount",
        ),
        Decimal::ZERO,
    )?;
    let bases: &[&str] = if xml.cii {
        &[
            "ram:SpecifiedLineTradeAgreement/ram:NetPriceProductTradePrice/ram:BasisQuantity",
            "ram:SpecifiedLineTradeAgreement/ram:GrossPriceProductTradePrice/ram:BasisQuantity",
        ]
    } else {
        &["cac:Price/cbc:BaseQuantity"]
    };
    let base = match bases
        .iter()
        .filter_map(|path| line.first(path))
        .map(decimal)
        .find(|base| *base != Some(Decimal::ZERO))
    {
        Some(base) => base?,
        None => one,
    };
    let charges = select(
        Some(line),
        p(
            "ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge",
            "cac:AllowanceCharge",
        ),
    );
    let total = |indicator: &str| -> Option<Decimal> {
        let amounts: Option<Vec<_>> = charges
            .iter()
            .filter(|charge| {
                normalized(
                    Some(**charge),
                    p("ram:ChargeIndicator/udt:Indicator", "cbc:ChargeIndicator"),
                ) == indicator
            })
            .flat_map(|charge| charge.all(p("ram:ActualAmount", "cbc:Amount")))
            .map(decimal)
            .collect();
        Some(Decimal::sum(amounts?)?.round(2))
    };
    let expected = net
        .checked_sub(total("true")?)?
        .checked_add(total("false")?)?;
    let product = quantity.checked_mul(price)?;
    let low = expected.checked_sub(slack)?.checked_mul(base)?;
    let high = expected.checked_add(slack)?.checked_mul(base)?;
    let (low, high) = if base.is_negative() {
        (high, low)
    } else {
        (low, high)
    };
    Some(product < low || product > high)
}

/// R008: elements without child elements and without text, except the
/// header trade delivery of CII by its qualified name `ram:` as KoSIT
/// checks it, and the order reference identifier of UBL.
fn empty_elements(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    for node in xml.root.descendants() {
        if !node.is_element()
            || node.children().any(|child| child.is_element())
            || !node.own_text().trim_ascii().is_empty()
        {
            continue;
        }
        let allowed = if xml.cii {
            node.qualified_name() == "ram:ApplicableHeaderTradeDelivery"
        } else {
            named(node, CBC, "ID")
                && node
                    .parent()
                    .is_some_and(|parent| named(parent, CAC, "OrderReference"))
        };
        if !allowed {
            R008.at(findings, node);
        }
        if findings.full() {
            return;
        }
    }
}
