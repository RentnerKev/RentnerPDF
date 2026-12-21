//! UBL 2.1 invoices and credit notes in the groups of EN 16931, following
//! its UBL binding (EN 16931-3-2).

use crate::xml::Node;

use super::model::{
    Address, AllowanceCharge, Classification, Contact, CreditTransfer, Delivery, DirectDebit,
    Identifier, Invoice, Item, ItemAttribute, Line, Note, Party, Payment, PaymentCard,
    PaymentMeans, Period, PrecedingInvoice, Price, SupportingDocument, Syntax, Tax, TaxSubtotal,
    Totals,
};
use super::query::{
    Query, Reader, Repeated, attribute_value, first_in, has_value, profile, split_charges,
};

type Element<'a, 'input> = Option<Node<'a, 'input>>;

/// The identifier of a bank assigned creditor (BT-90), not of a party.
fn is_creditor_id(id: Node<'_, '_>) -> bool {
    attribute_value(Some(id), "schemeID") == Some("SEPA")
}

fn party_ids<'a, 'input>(element: Element<'a, 'input>) -> Vec<Node<'a, 'input>> {
    element
        .all("cac:PartyIdentification")
        .into_iter()
        .flat_map(|identification| identification.all("cbc:ID"))
        .collect()
}

fn has_type(document: Node<'_, '_>, type_code: &str) -> bool {
    has_value(document, "cbc:DocumentTypeCode", type_code)
}

fn address(r: &Reader, element: Element<'_, '_>) -> Option<Address> {
    let element = element?;
    Some(Address {
        line1: r.text(element, "cbc:StreetName"),
        line2: r.text(element, "cbc:AdditionalStreetName"),
        line3: r.text(element, "cac:AddressLine/cbc:Line"),
        city: r.text(element, "cbc:CityName"),
        postal_code: r.text(element, "cbc:PostalZone"),
        country_code: r.text(element, "cac:Country/cbc:IdentificationCode"),
        subdivision: r.text(element, "cbc:CountrySubentity"),
        location: r.location(element),
    })
}

fn contact(r: &Reader, element: Element<'_, '_>) -> Option<Contact> {
    let element = element?;
    Some(Contact {
        name: r.text(element, "cbc:Name"),
        telephone: r.text(element, "cbc:Telephone"),
        email: r.text(element, "cbc:ElectronicMail"),
        location: r.location(element),
    })
}

/// A party of the group `element`, whose fields are in `fields`. The seller
/// and the buyer have a legal name; the payee and the tax representative
/// have a party name in its place.
fn party(
    r: &Reader,
    element: Element<'_, '_>,
    fields: Element<'_, '_>,
    legal_name: bool,
) -> Option<Party> {
    let element = element?;
    let legal = fields.first("cac:PartyLegalEntity");
    let schemes = fields.all("cac:PartyTaxScheme");
    let vat = schemes
        .iter()
        .position(|scheme| has_value(*scheme, "cac:TaxScheme/cbc:ID", "VAT"));
    let other = schemes
        .iter()
        .enumerate()
        .find(|(index, _)| Some(*index) != vat)
        .map(|(_, scheme)| *scheme);
    let party_name = r.text(fields, "cac:PartyName/cbc:Name");
    let mut ids = party_ids(fields);
    ids.retain(|id| !is_creditor_id(*id));
    Some(Party {
        name: if legal_name {
            r.text(legal, "cbc:RegistrationName")
        } else {
            party_name.clone()
        },
        vat_id: r.text(
            vat.and_then(|index| schemes.get(index).copied()),
            "cbc:CompanyID",
        ),
        tax_registration_id: r.text(other, "cbc:CompanyID"),
        ids: r
            .repeated(ids, Identifier::BYTES)
            .into_iter()
            .map(|id| r.identifier_of(id))
            .collect(),
        trading_name: legal_name.then_some(party_name).flatten(),
        legal_registration_id: r.identifier(legal.first("cbc:CompanyID")),
        additional_legal_information: r.text(legal, "cbc:CompanyLegalForm"),
        electronic_address: r.identifier(fields.first("cbc:EndpointID")),
        address: address(r, fields.first("cac:PostalAddress")),
        contact: contact(r, fields.first("cac:Contact")),
        location: r.location(element),
    })
}

fn tax(r: &Reader, element: Element<'_, '_>) -> Option<Tax> {
    let element = element?;
    Some(Tax {
        category: r.text(element, "cbc:ID"),
        rate: r.text(element, "cbc:Percent"),
        exemption_reason: r.text(element, "cbc:TaxExemptionReason"),
        exemption_reason_code: r.text(element, "cbc:TaxExemptionReasonCode"),
        scheme: r.text(element, "cac:TaxScheme/cbc:ID"),
        location: r.location(element),
    })
}

fn allowance_charge(r: &Reader, element: Node<'_, '_>) -> AllowanceCharge {
    AllowanceCharge {
        charge_indicator: r.text(element, "cbc:ChargeIndicator"),
        amount: r.amount(element.first("cbc:Amount")),
        base_amount: r.amount(element.first("cbc:BaseAmount")),
        percentage: r.text(element, "cbc:MultiplierFactorNumeric"),
        reason: r.text(element, "cbc:AllowanceChargeReason"),
        reason_code: r.text(element, "cbc:AllowanceChargeReasonCode"),
        tax: tax(r, element.first("cac:TaxCategory")),
        location: r.location(element),
    }
}

fn allowances_and_charges(
    r: &Reader,
    parent: Node<'_, '_>,
) -> (Vec<AllowanceCharge>, Vec<AllowanceCharge>) {
    split_charges(
        r,
        parent.all("cac:AllowanceCharge"),
        "cbc:ChargeIndicator",
        |element| allowance_charge(r, element),
    )
}

fn period(r: &Reader, element: Element<'_, '_>) -> Option<Period> {
    let element = element?;
    Some(Period {
        start: r.date(element.first("cbc:StartDate")),
        end: r.date(element.first("cbc:EndDate")),
        location: r.location(element),
    })
}

fn delivery(r: &Reader, element: Element<'_, '_>) -> Option<Delivery> {
    let element = element?;
    let delivery = Delivery {
        party_name: r.text(element, "cac:DeliveryParty/cac:PartyName/cbc:Name"),
        location_id: r.identifier(element.first("cac:DeliveryLocation/cbc:ID")),
        date: r.date(element.first("cbc:ActualDeliveryDate")),
        address: address(r, element.first("cac:DeliveryLocation/cac:Address")),
        location: r.location(element),
    };
    // As in CII: a delivery without any of its values is absent.
    let has_any = delivery.party_name.is_some()
        || delivery.location_id.is_some()
        || delivery.date.is_some()
        || delivery.address.is_some();
    has_any.then_some(delivery)
}

fn payment_means(r: &Reader, element: Node<'_, '_>) -> PaymentMeans {
    let code = element.first("cbc:PaymentMeansCode");
    let account = element.first("cac:PayeeFinancialAccount");
    let card = element.first("cac:CardAccount");
    let credit_transfer = CreditTransfer {
        account_id: r.text(account, "cbc:ID"),
        account_name: r.text(account, "cbc:Name"),
        provider_id: r.text(account, "cac:FinancialInstitutionBranch/cbc:ID"),
    };
    let card = PaymentCard {
        number: r.text(card, "cbc:PrimaryAccountNumberID"),
        holder_name: r.text(card, "cbc:HolderName"),
    };
    PaymentMeans {
        type_code: r.value(code),
        information: r.attribute(code, "name"),
        credit_transfer: (credit_transfer != CreditTransfer::default()).then_some(credit_transfer),
        card: (card != PaymentCard::default()).then_some(card),
        location: r.location(element),
    }
}

fn payment(r: &Reader, root: Node<'_, '_>) -> Payment {
    let means = r.repeated(root.all("cac:PaymentMeans"), PaymentMeans::BYTES);
    let creditor_id = party_ids(root.first("cac:AccountingSupplierParty/cac:Party"))
        .into_iter()
        .chain(party_ids(root.first("cac:PayeeParty")))
        .find(|id| is_creditor_id(*id));
    let direct_debit = DirectDebit {
        mandate_reference: r.value(first_in(&means, "cac:PaymentMandate/cbc:ID")),
        creditor_id: r.value(creditor_id),
        debited_account_id: r.value(first_in(
            &means,
            "cac:PaymentMandate/cac:PayerFinancialAccount/cbc:ID",
        )),
    };
    Payment {
        means: means
            .iter()
            .map(|element| payment_means(r, *element))
            .collect(),
        remittance_information: r.value(first_in(&means, "cbc:PaymentID")),
        direct_debit: (direct_debit != DirectDebit::default()).then_some(direct_debit),
    }
}

fn item_attribute(r: &Reader, element: Node<'_, '_>) -> ItemAttribute {
    ItemAttribute {
        name: r.text(element, "cbc:Name"),
        value: r.text(element, "cbc:Value"),
        location: r.location(element),
    }
}

fn item(r: &Reader, element: Element<'_, '_>) -> Option<Item> {
    let element = element?;
    let codes: Vec<_> = element
        .all("cac:CommodityClassification")
        .into_iter()
        .filter_map(|classification| classification.first("cbc:ItemClassificationCode"))
        .collect();
    Some(Item {
        name: r.text(element, "cbc:Name"),
        description: r.text(element, "cbc:Description"),
        seller_id: r.text(element, "cac:SellersItemIdentification/cbc:ID"),
        buyer_id: r.text(element, "cac:BuyersItemIdentification/cbc:ID"),
        standard_id: r.identifier(element.first("cac:StandardItemIdentification/cbc:ID")),
        classifications: r
            .repeated(codes, Classification::BYTES)
            .into_iter()
            .map(|code| r.classification_of(code))
            .collect(),
        origin_country: r.text(element, "cac:OriginCountry/cbc:IdentificationCode"),
        attributes: r
            .repeated(
                element.all("cac:AdditionalItemProperty"),
                ItemAttribute::BYTES,
            )
            .into_iter()
            .map(|attribute| item_attribute(r, attribute))
            .collect(),
        location: r.location(element),
    })
}

fn line(r: &Reader, element: Node<'_, '_>, credit_note: bool) -> Line {
    let product = element.first("cac:Item");
    let price = element.first("cac:Price");
    let price_discount = price.first("cac:AllowanceCharge");
    let object = element
        .all("cac:DocumentReference")
        .into_iter()
        .find(|document| has_type(*document, "130"));
    let (allowances, charges) = allowances_and_charges(r, element);
    Line {
        id: r.text(element, "cbc:ID"),
        note: r.text(element, "cbc:Note"),
        object_id: r.identifier(object.first("cbc:ID")),
        quantity: r.quantity(element.first(if credit_note {
            "cbc:CreditedQuantity"
        } else {
            "cbc:InvoicedQuantity"
        })),
        net_amount: r.amount(element.first("cbc:LineExtensionAmount")),
        order_line_reference: r.text(element, "cac:OrderLineReference/cbc:LineID"),
        buyer_accounting_reference: r.text(element, "cbc:AccountingCost"),
        period: period(r, element.first("cac:InvoicePeriod")),
        allowances,
        charges,
        price: Price {
            net_price: r.amount(price.first("cbc:PriceAmount")),
            discount: r.amount(price_discount.first("cbc:Amount")),
            gross_price: r.amount(price_discount.first("cbc:BaseAmount")),
            base_quantity: r.quantity(price.first("cbc:BaseQuantity")),
        },
        tax: tax(r, product.first("cac:ClassifiedTaxCategory")),
        item: item(r, product),
        location: r.location(element),
    }
}

/// A note (BT-22); UBL has no subject code (BT-21) of its own.
fn note(r: &Reader, element: Node<'_, '_>) -> Note {
    Note {
        subject_code: None,
        content: r.value(Some(element)),
        location: r.location(element),
    }
}

fn preceding_invoice(r: &Reader, element: Node<'_, '_>) -> PrecedingInvoice {
    PrecedingInvoice {
        number: r.text(element, "cac:InvoiceDocumentReference/cbc:ID"),
        issue_date: r.date(element.first("cac:InvoiceDocumentReference/cbc:IssueDate")),
        location: r.location(element),
    }
}

fn tax_subtotal(r: &Reader, element: Node<'_, '_>) -> TaxSubtotal {
    TaxSubtotal {
        tax: tax(r, element.first("cac:TaxCategory")),
        taxable_amount: r.amount(element.first("cbc:TaxableAmount")),
        tax_amount: r.amount(element.first("cbc:TaxAmount")),
        location: r.location(element),
    }
}

fn supporting_document(r: &Reader, element: Node<'_, '_>) -> SupportingDocument {
    SupportingDocument {
        id: r.text(element, "cbc:ID"),
        description: r.text(element, "cbc:DocumentDescription"),
        uri: r.text(element, "cac:Attachment/cac:ExternalReference/cbc:URI"),
        attachment: r
            .binary_object(element.first("cac:Attachment/cbc:EmbeddedDocumentBinaryObject")),
        location: r.location(element),
    }
}

/// The invoice or credit note in a UBL root element.
pub(super) fn read(r: &Reader, root: Node<'_, '_>, syntax: Syntax) -> Invoice {
    let credit_note = syntax == Syntax::UblCreditNote;
    let specification_id = r.text(root, "cbc:CustomizationID");
    let currency = r.text(root, "cbc:DocumentCurrencyCode");
    let documents = root.all("cac:AdditionalDocumentReference");
    // A credit note has no ProjectReference but a document of type 50.
    let project_document = documents
        .iter()
        .position(|document| credit_note && has_type(*document, "50"));
    let supporting_documents: Vec<_> = documents
        .iter()
        .enumerate()
        .filter(|(index, document)| {
            Some(*index) != project_document && !has_type(**document, "130")
        })
        .map(|(_, document)| *document)
        .collect();
    // A second total can repeat the VAT in the currency of the tax office,
    // which may be the invoice currency too. The VAT of the invoice is the
    // total with the breakdown; the currency tells two alike apart, and
    // the first of the best rank wins.
    let tax_totals = root.all("cac:TaxTotal");
    let currency_value = currency.as_ref().map(|currency| currency.value.as_str());
    let mut tax_total = None;
    let mut best = u8::MAX;
    for (index, total) in tax_totals.iter().enumerate() {
        let rank = u8::from(total.first("cac:TaxSubtotal").is_none()) * 2
            + u8::from(
                attribute_value(total.first("cbc:TaxAmount"), "currencyID") != currency_value,
            );
        if rank < best {
            best = rank;
            tax_total = Some(index);
        }
    }
    let other_total = tax_totals
        .iter()
        .enumerate()
        .find(|(index, _)| Some(*index) != tax_total)
        .map(|(_, total)| *total);
    let tax_total = tax_total.and_then(|index| tax_totals.get(index).copied());
    let monetary = root.first("cac:LegalMonetaryTotal");
    let amount = |name| r.amount(monetary.first(name));
    let supplier = root.first("cac:AccountingSupplierParty");
    let customer = root.first("cac:AccountingCustomerParty");
    let payee = root.first("cac:PayeeParty");
    let representative = root.first("cac:TaxRepresentativeParty");
    let (allowances, charges) = allowances_and_charges(r, root);
    Invoice {
        syntax,
        profile: profile(specification_id.as_ref()),
        specification_id,
        business_process_id: r.text(root, "cbc:ProfileID"),
        number: r.text(root, "cbc:ID"),
        type_code: r.text(
            root,
            if credit_note {
                "cbc:CreditNoteTypeCode"
            } else {
                "cbc:InvoiceTypeCode"
            },
        ),
        issue_date: r.date(root.first("cbc:IssueDate")),
        // A credit note has its due date in the payment means.
        due_date: r.date(
            root.first("cbc:DueDate")
                .or_else(|| first_in(&root.all("cac:PaymentMeans"), "cbc:PaymentDueDate")),
        ),
        currency,
        tax_currency: r.text(root, "cbc:TaxCurrencyCode"),
        tax_point_date: r.date(root.first("cbc:TaxPointDate")),
        tax_point_date_code: r.text(root, "cac:InvoicePeriod/cbc:DescriptionCode"),
        buyer_reference: r.text(root, "cbc:BuyerReference"),
        project_reference: r.text(root, "cac:ProjectReference/cbc:ID").or_else(|| {
            r.text(
                project_document.and_then(|index| documents.get(index).copied()),
                "cbc:ID",
            )
        }),
        contract_reference: r.text(root, "cac:ContractDocumentReference/cbc:ID"),
        purchase_order_reference: r.text(root, "cac:OrderReference/cbc:ID"),
        sales_order_reference: r.text(root, "cac:OrderReference/cbc:SalesOrderID"),
        receiving_advice_reference: r.text(root, "cac:ReceiptDocumentReference/cbc:ID"),
        despatch_advice_reference: r.text(root, "cac:DespatchDocumentReference/cbc:ID"),
        tender_or_lot_reference: r.text(root, "cac:OriginatorDocumentReference/cbc:ID"),
        invoiced_object_id: r.identifier(
            documents
                .iter()
                .copied()
                .find(|document| has_type(*document, "130"))
                .first("cbc:ID"),
        ),
        buyer_accounting_reference: r.text(root, "cbc:AccountingCost"),
        payment_terms: r.text(root, "cac:PaymentTerms/cbc:Note"),
        notes: r
            .repeated(root.all("cbc:Note"), Note::BYTES)
            .into_iter()
            .map(|element| note(r, element))
            .collect(),
        preceding_invoices: r
            .repeated(root.all("cac:BillingReference"), PrecedingInvoice::BYTES)
            .into_iter()
            .map(|element| preceding_invoice(r, element))
            .collect(),
        seller: party(r, supplier, supplier.first("cac:Party"), true),
        buyer: party(r, customer, customer.first("cac:Party"), true),
        payee: party(r, payee, payee, false),
        tax_representative: party(r, representative, representative, false),
        delivery: delivery(r, root.first("cac:Delivery")),
        invoicing_period: period(r, root.first("cac:InvoicePeriod")),
        payment: payment(r, root),
        allowances,
        charges,
        totals: Totals {
            line_net_amount: amount("cbc:LineExtensionAmount"),
            allowance_total: amount("cbc:AllowanceTotalAmount"),
            charge_total: amount("cbc:ChargeTotalAmount"),
            tax_exclusive: amount("cbc:TaxExclusiveAmount"),
            tax_total: r.amount(tax_total.first("cbc:TaxAmount")),
            tax_total_in_tax_currency: r.amount(other_total.first("cbc:TaxAmount")),
            tax_inclusive: amount("cbc:TaxInclusiveAmount"),
            prepaid_amount: amount("cbc:PrepaidAmount"),
            rounding_amount: amount("cbc:PayableRoundingAmount"),
            payable_amount: amount("cbc:PayableAmount"),
        },
        tax_breakdown: r
            .repeated(tax_total.all("cac:TaxSubtotal"), TaxSubtotal::BYTES)
            .into_iter()
            .map(|element| tax_subtotal(r, element))
            .collect(),
        supporting_documents: r
            .repeated(supporting_documents, SupportingDocument::BYTES)
            .into_iter()
            .map(|element| supporting_document(r, element))
            .collect(),
        lines: r
            .repeated(
                root.all(if credit_note {
                    "cac:CreditNoteLine"
                } else {
                    "cac:InvoiceLine"
                }),
                Line::BYTES,
            )
            .into_iter()
            .map(|element| line(r, element, credit_note))
            .collect(),
        location: r.location(root),
    }
}
