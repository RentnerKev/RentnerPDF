//! The Cross Industry Invoice of Factur-X, ZUGFeRD 2.x and XRechnung (CII)
//! in the groups of EN 16931, following its CII binding (EN 16931-3-3).

use crate::xml::Node;

use super::model::{
    Address, AllowanceCharge, Classification, Contact, CreditTransfer, Date, Delivery, DirectDebit,
    Identifier, Invoice, Item, ItemAttribute, Line, Note, Party, Payment, PaymentCard,
    PaymentMeans, Period, PrecedingInvoice, Price, SupportingDocument, Syntax, Tax, TaxSubtotal,
    Totals, Value,
};
use super::query::{
    Query, Reader, Repeated, attribute_value, first_in, has_value, profile, split_charges,
};

type Element<'a, 'input> = Option<Node<'a, 'input>>;

/// The date in a container such as `ram:IssueDateTime`.
fn date(r: &Reader, container: Element<'_, '_>) -> Option<Date> {
    r.date(
        container
            .first("udt:DateTimeString")
            .or_else(|| container.first("qdt:DateTimeString"))
            .or_else(|| container.first("udt:DateString")),
    )
}

/// A referenced document's identifier, with its reference type as scheme.
fn document_id(r: &Reader, document: Element<'_, '_>) -> Option<Identifier> {
    Some(Identifier {
        value: r.text(document, "ram:IssuerAssignedID")?,
        scheme: r.text(document, "ram:ReferenceTypeCode"),
    })
}

/// The first document of the type code.
fn document_of_type<'a, 'input>(
    documents: &[Node<'a, 'input>],
    type_code: &str,
) -> Element<'a, 'input> {
    documents
        .iter()
        .copied()
        .find(|document| has_value(*document, "ram:TypeCode", type_code))
}

fn address(r: &Reader, element: Element<'_, '_>) -> Option<Address> {
    let element = element?;
    Some(Address {
        line1: r.text(element, "ram:LineOne"),
        line2: r.text(element, "ram:LineTwo"),
        line3: r.text(element, "ram:LineThree"),
        city: r.text(element, "ram:CityName"),
        postal_code: r.text(element, "ram:PostcodeCode"),
        country_code: r.text(element, "ram:CountryID"),
        subdivision: r.text(element, "ram:CountrySubDivisionName"),
        location: r.location(element),
    })
}

fn contact(r: &Reader, element: Element<'_, '_>) -> Option<Contact> {
    let element = element?;
    Some(Contact {
        name: r
            .text(element, "ram:PersonName")
            .or_else(|| r.text(element, "ram:DepartmentName")),
        telephone: r.text(
            element,
            "ram:TelephoneUniversalCommunication/ram:CompleteNumber",
        ),
        email: r.text(element, "ram:EmailURIUniversalCommunication/ram:URIID"),
        location: r.location(element),
    })
}

fn party(r: &Reader, element: Element<'_, '_>) -> Option<Party> {
    let element = element?;
    let legal = element.first("ram:SpecifiedLegalOrganization");
    let registrations: Vec<_> = element
        .all("ram:SpecifiedTaxRegistration")
        .into_iter()
        .map(|registration| registration.first("ram:ID"))
        .collect();
    let registration = |scheme: &str| {
        r.value(
            registrations
                .iter()
                .copied()
                .find(|id| attribute_value(*id, "schemeID") == Some(scheme))
                .flatten(),
        )
    };
    Some(Party {
        name: r.text(element, "ram:Name"),
        vat_id: registration("VA"),
        tax_registration_id: registration("FC"),
        ids: r
            .repeated(element.all("ram:ID"), Identifier::BYTES)
            .into_iter()
            .chain(r.repeated(element.all("ram:GlobalID"), Identifier::BYTES))
            .map(|id| r.identifier_of(id))
            .collect(),
        trading_name: r.text(legal, "ram:TradingBusinessName"),
        legal_registration_id: r.identifier(legal.first("ram:ID")),
        additional_legal_information: r.text(element, "ram:Description"),
        electronic_address: r.identifier(element.first("ram:URIUniversalCommunication/ram:URIID")),
        address: address(r, element.first("ram:PostalTradeAddress")),
        contact: contact(r, element.first("ram:DefinedTradeContact")),
        location: r.location(element),
    })
}

fn tax(r: &Reader, element: Element<'_, '_>) -> Option<Tax> {
    let element = element?;
    Some(Tax {
        category: r.text(element, "ram:CategoryCode"),
        rate: r.text(element, "ram:RateApplicablePercent"),
        exemption_reason: r.text(element, "ram:ExemptionReason"),
        exemption_reason_code: r.text(element, "ram:ExemptionReasonCode"),
        scheme: r.text(element, "ram:TypeCode"),
        location: r.location(element),
    })
}

fn allowance_charge(r: &Reader, element: Node<'_, '_>) -> AllowanceCharge {
    AllowanceCharge {
        charge_indicator: r.text(element, "ram:ChargeIndicator/udt:Indicator"),
        amount: r.amount(element.first("ram:ActualAmount")),
        base_amount: r.amount(element.first("ram:BasisAmount")),
        percentage: r.text(element, "ram:CalculationPercent"),
        reason: r.text(element, "ram:Reason"),
        reason_code: r.text(element, "ram:ReasonCode"),
        tax: tax(r, element.first("ram:CategoryTradeTax")),
        location: r.location(element),
    }
}

fn allowances_and_charges(
    r: &Reader,
    settlement: Element<'_, '_>,
) -> (Vec<AllowanceCharge>, Vec<AllowanceCharge>) {
    split_charges(
        r,
        settlement.all("ram:SpecifiedTradeAllowanceCharge"),
        "ram:ChargeIndicator/udt:Indicator",
        |element| allowance_charge(r, element),
    )
}

fn period(r: &Reader, element: Element<'_, '_>) -> Option<Period> {
    let element = element?;
    Some(Period {
        start: date(r, element.first("ram:StartDateTime")),
        end: date(r, element.first("ram:EndDateTime")),
        location: r.location(element),
    })
}

/// Delivery information, absent without values: CII always has the element.
fn delivery(r: &Reader, element: Element<'_, '_>) -> Option<Delivery> {
    let element = element?;
    let ship_to = element.first("ram:ShipToTradeParty");
    let delivery = Delivery {
        party_name: r.text(ship_to, "ram:Name"),
        location_id: r.identifier(
            ship_to
                .first("ram:ID")
                .or_else(|| ship_to.first("ram:GlobalID")),
        ),
        date: date(
            r,
            element.first("ram:ActualDeliverySupplyChainEvent/ram:OccurrenceDateTime"),
        ),
        address: address(r, ship_to.first("ram:PostalTradeAddress")),
        location: r.location(element),
    };
    let has_any = delivery.party_name.is_some()
        || delivery.location_id.is_some()
        || delivery.date.is_some()
        || delivery.address.is_some();
    has_any.then_some(delivery)
}

fn payment_means(r: &Reader, element: Node<'_, '_>) -> PaymentMeans {
    let account = element.first("ram:PayeePartyCreditorFinancialAccount");
    let card = element.first("ram:ApplicableTradeSettlementFinancialCard");
    let credit_transfer = CreditTransfer {
        account_id: r
            .text(account, "ram:IBANID")
            .or_else(|| r.text(account, "ram:ProprietaryID")),
        account_name: r.text(account, "ram:AccountName"),
        provider_id: r.text(
            element,
            "ram:PayeeSpecifiedCreditorFinancialInstitution/ram:BICID",
        ),
    };
    let card = PaymentCard {
        number: r.text(card, "ram:ID"),
        holder_name: r.text(card, "ram:CardholderName"),
    };
    PaymentMeans {
        type_code: r.text(element, "ram:TypeCode"),
        information: r.text(element, "ram:Information"),
        credit_transfer: (credit_transfer != CreditTransfer::default()).then_some(credit_transfer),
        card: (card != PaymentCard::default()).then_some(card),
        location: r.location(element),
    }
}

fn payment(r: &Reader, settlement: Element<'_, '_>) -> Payment {
    let means = r.repeated(
        settlement.all("ram:SpecifiedTradeSettlementPaymentMeans"),
        PaymentMeans::BYTES,
    );
    let direct_debit = DirectDebit {
        mandate_reference: r.value(first_in(
            &settlement.all("ram:SpecifiedTradePaymentTerms"),
            "ram:DirectDebitMandateID",
        )),
        creditor_id: r.text(settlement, "ram:CreditorReferenceID"),
        debited_account_id: r.value(first_in(
            &means,
            "ram:PayerPartyDebtorFinancialAccount/ram:IBANID",
        )),
    };
    Payment {
        means: means
            .iter()
            .map(|element| payment_means(r, *element))
            .collect(),
        remittance_information: r.text(settlement, "ram:PaymentReference"),
        direct_debit: (direct_debit != DirectDebit::default()).then_some(direct_debit),
    }
}

fn totals(r: &Reader, settlement: Element<'_, '_>, currency: Option<&Value>) -> Totals {
    let summation = settlement.first("ram:SpecifiedTradeSettlementHeaderMonetarySummation");
    let amount = |name| r.amount(summation.first(name));
    // A second amount can repeat the VAT in the currency of the tax office.
    let tax_totals = summation.all("ram:TaxTotalAmount");
    let currency = currency.map(|currency| currency.value.as_str());
    let tax_total = tax_totals
        .iter()
        .position(|total| attribute_value(Some(*total), "currencyID") == currency)
        .or((!tax_totals.is_empty()).then_some(0));
    let other = tax_totals
        .iter()
        .enumerate()
        .find(|(index, _)| Some(*index) != tax_total)
        .map(|(_, total)| *total);
    Totals {
        line_net_amount: amount("ram:LineTotalAmount"),
        allowance_total: amount("ram:AllowanceTotalAmount"),
        charge_total: amount("ram:ChargeTotalAmount"),
        tax_exclusive: amount("ram:TaxBasisTotalAmount"),
        tax_total: r.amount(tax_total.and_then(|index| tax_totals.get(index).copied())),
        tax_total_in_tax_currency: r.amount(other),
        tax_inclusive: amount("ram:GrandTotalAmount"),
        prepaid_amount: amount("ram:TotalPrepaidAmount"),
        rounding_amount: amount("ram:RoundingAmount"),
        payable_amount: amount("ram:DuePayableAmount"),
    }
}

fn item_attribute(r: &Reader, element: Node<'_, '_>) -> ItemAttribute {
    ItemAttribute {
        name: r.text(element, "ram:Description"),
        value: r.text(element, "ram:Value"),
        location: r.location(element),
    }
}

fn item(r: &Reader, element: Element<'_, '_>) -> Option<Item> {
    let element = element?;
    let codes: Vec<_> = element
        .all("ram:DesignatedProductClassification")
        .into_iter()
        .filter_map(|classification| classification.first("ram:ClassCode"))
        .collect();
    Some(Item {
        name: r.text(element, "ram:Name"),
        description: r.text(element, "ram:Description"),
        seller_id: r.text(element, "ram:SellerAssignedID"),
        buyer_id: r.text(element, "ram:BuyerAssignedID"),
        standard_id: r.identifier(element.first("ram:GlobalID")),
        classifications: r
            .repeated(codes, Classification::BYTES)
            .into_iter()
            .map(|code| r.classification_of(code))
            .collect(),
        origin_country: r.text(element, "ram:OriginTradeCountry/ram:ID"),
        attributes: r
            .repeated(
                element.all("ram:ApplicableProductCharacteristic"),
                ItemAttribute::BYTES,
            )
            .into_iter()
            .map(|attribute| item_attribute(r, attribute))
            .collect(),
        location: r.location(element),
    })
}

/// The price of a line that EN 16931 uses. In the EXTENDED profile of
/// ZUGFeRD 2.6, further prices of the same name have a type code.
pub(super) fn price_of_line<'a, 'input>(
    agreement: Option<Node<'a, 'input>>,
    name: &str,
) -> Option<Node<'a, 'input>> {
    let prices = agreement.all(name);
    prices
        .iter()
        .find(|price| price.first("ram:TypeCode").is_none())
        .or(prices.first())
        .copied()
}

fn line(r: &Reader, element: Node<'_, '_>) -> Line {
    let document = element.first("ram:AssociatedDocumentLineDocument");
    let agreement = element.first("ram:SpecifiedLineTradeAgreement");
    let settlement = element.first("ram:SpecifiedLineTradeSettlement");
    let net = price_of_line(agreement, "ram:NetPriceProductTradePrice");
    let gross = price_of_line(agreement, "ram:GrossPriceProductTradePrice");
    let (allowances, charges) = allowances_and_charges(r, settlement);
    Line {
        id: r.text(document, "ram:LineID"),
        note: r.text(document, "ram:IncludedNote/ram:Content"),
        object_id: document_id(
            r,
            document_of_type(&settlement.all("ram:AdditionalReferencedDocument"), "130"),
        ),
        quantity: r.quantity(element.first("ram:SpecifiedLineTradeDelivery/ram:BilledQuantity")),
        net_amount: r.amount(
            settlement
                .first("ram:SpecifiedTradeSettlementLineMonetarySummation/ram:LineTotalAmount"),
        ),
        order_line_reference: r.text(agreement, "ram:BuyerOrderReferencedDocument/ram:LineID"),
        buyer_accounting_reference: r.text(
            settlement,
            "ram:ReceivableSpecifiedTradeAccountingAccount/ram:ID",
        ),
        period: period(r, settlement.first("ram:BillingSpecifiedPeriod")),
        allowances,
        charges,
        price: Price {
            net_price: r.amount(net.first("ram:ChargeAmount")),
            discount: r.amount(gross.first("ram:AppliedTradeAllowanceCharge/ram:ActualAmount")),
            gross_price: r.amount(gross.first("ram:ChargeAmount")),
            base_quantity: r.quantity(
                net.first("ram:BasisQuantity")
                    .or_else(|| gross.first("ram:BasisQuantity")),
            ),
        },
        tax: tax(r, settlement.first("ram:ApplicableTradeTax")),
        item: item(r, element.first("ram:SpecifiedTradeProduct")),
        location: r.location(element),
    }
}

fn note(r: &Reader, element: Node<'_, '_>) -> Note {
    Note {
        subject_code: r.text(element, "ram:SubjectCode"),
        content: r.text(element, "ram:Content"),
        location: r.location(element),
    }
}

fn preceding_invoice(r: &Reader, element: Node<'_, '_>) -> PrecedingInvoice {
    PrecedingInvoice {
        number: r.text(element, "ram:IssuerAssignedID"),
        issue_date: date(r, element.first("ram:FormattedIssueDateTime")),
        location: r.location(element),
    }
}

/// A VAT breakdown: an `ram:ApplicableTradeTax` of the settlement.
fn tax_subtotal(r: &Reader, element: Node<'_, '_>) -> TaxSubtotal {
    TaxSubtotal {
        tax: tax(r, Some(element)),
        taxable_amount: r.amount(element.first("ram:BasisAmount")),
        tax_amount: r.amount(element.first("ram:CalculatedAmount")),
        location: r.location(element),
    }
}

fn supporting_document(r: &Reader, element: Node<'_, '_>) -> SupportingDocument {
    SupportingDocument {
        id: r.text(element, "ram:IssuerAssignedID"),
        description: r.text(element, "ram:Name"),
        uri: r.text(element, "ram:URIID"),
        attachment: r.binary_object(element.first("ram:AttachmentBinaryObject")),
        location: r.location(element),
    }
}

/// The invoice in a `rsm:CrossIndustryInvoice` element.
pub(super) fn read(r: &Reader, root: Node<'_, '_>) -> Invoice {
    let context = root.first("rsm:ExchangedDocumentContext");
    let header = root.first("rsm:ExchangedDocument");
    let transaction = root.first("rsm:SupplyChainTradeTransaction");
    let agreement = transaction.first("ram:ApplicableHeaderTradeAgreement");
    let delivery_terms = transaction.first("ram:ApplicableHeaderTradeDelivery");
    let settlement = transaction.first("ram:ApplicableHeaderTradeSettlement");
    let documents = agreement.all("ram:AdditionalReferencedDocument");
    let mut supporting_documents = documents.clone();
    supporting_documents.retain(|document| has_value(*document, "ram:TypeCode", "916"));
    let terms = settlement.all("ram:SpecifiedTradePaymentTerms");
    let taxes = r.repeated(settlement.all("ram:ApplicableTradeTax"), TaxSubtotal::BYTES);
    let specification_id = r.text(
        context,
        "ram:GuidelineSpecifiedDocumentContextParameter/ram:ID",
    );
    let currency = r.text(settlement, "ram:InvoiceCurrencyCode");
    let (allowances, charges) = allowances_and_charges(r, settlement);
    Invoice {
        syntax: Syntax::Cii,
        profile: profile(specification_id.as_ref()),
        business_process_id: r.text(
            context,
            "ram:BusinessProcessSpecifiedDocumentContextParameter/ram:ID",
        ),
        specification_id,
        number: r.text(header, "ram:ID"),
        type_code: r.text(header, "ram:TypeCode"),
        issue_date: date(r, header.first("ram:IssueDateTime")),
        due_date: date(r, first_in(&terms, "ram:DueDateDateTime")),
        tax_currency: r.text(settlement, "ram:TaxCurrencyCode"),
        tax_point_date: date(r, first_in(&taxes, "ram:TaxPointDate")),
        tax_point_date_code: r.value(first_in(&taxes, "ram:DueDateTypeCode")),
        buyer_reference: r.text(agreement, "ram:BuyerReference"),
        project_reference: r.text(agreement, "ram:SpecifiedProcuringProject/ram:ID"),
        contract_reference: r.text(
            agreement,
            "ram:ContractReferencedDocument/ram:IssuerAssignedID",
        ),
        purchase_order_reference: r.text(
            agreement,
            "ram:BuyerOrderReferencedDocument/ram:IssuerAssignedID",
        ),
        sales_order_reference: r.text(
            agreement,
            "ram:SellerOrderReferencedDocument/ram:IssuerAssignedID",
        ),
        receiving_advice_reference: r.text(
            delivery_terms,
            "ram:ReceivingAdviceReferencedDocument/ram:IssuerAssignedID",
        ),
        despatch_advice_reference: r.text(
            delivery_terms,
            "ram:DespatchAdviceReferencedDocument/ram:IssuerAssignedID",
        ),
        tender_or_lot_reference: r.text(document_of_type(&documents, "50"), "ram:IssuerAssignedID"),
        invoiced_object_id: document_id(r, document_of_type(&documents, "130")),
        buyer_accounting_reference: r.text(
            settlement,
            "ram:ReceivableSpecifiedTradeAccountingAccount/ram:ID",
        ),
        payment_terms: r.value(first_in(&terms, "ram:Description")),
        notes: r
            .repeated(header.all("ram:IncludedNote"), Note::BYTES)
            .into_iter()
            .map(|element| note(r, element))
            .collect(),
        preceding_invoices: r
            .repeated(
                settlement.all("ram:InvoiceReferencedDocument"),
                PrecedingInvoice::BYTES,
            )
            .into_iter()
            .map(|element| preceding_invoice(r, element))
            .collect(),
        seller: party(r, agreement.first("ram:SellerTradeParty")),
        buyer: party(r, agreement.first("ram:BuyerTradeParty")),
        payee: party(r, settlement.first("ram:PayeeTradeParty")),
        tax_representative: party(r, agreement.first("ram:SellerTaxRepresentativeTradeParty")),
        delivery: delivery(r, delivery_terms),
        invoicing_period: period(r, settlement.first("ram:BillingSpecifiedPeriod")),
        payment: payment(r, settlement),
        allowances,
        charges,
        totals: totals(r, settlement, currency.as_ref()),
        currency,
        tax_breakdown: taxes
            .iter()
            .map(|element| tax_subtotal(r, *element))
            .collect(),
        supporting_documents: r
            .repeated(supporting_documents, SupportingDocument::BYTES)
            .into_iter()
            .map(|element| supporting_document(r, element))
            .collect(),
        lines: r
            .repeated(
                transaction.all("ram:IncludedSupplyChainTradeLineItem"),
                Line::BYTES,
            )
            .into_iter()
            .map(|element| line(r, element))
            .collect(),
        location: r.location(root),
    }
}
