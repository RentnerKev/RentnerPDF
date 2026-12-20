//! The business data of an invoice as its XML has it, in the groups of
//! EN 16931. Every value keeps its original text and its location; the
//! JSON of `readXmlInvoice()` has the same shape with camelCase names.

/// Where an element of the XML starts.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Location {
    /// One-based line of the start tag.
    pub line: u32,
    /// One-based column of the `<` of the start tag, in UTF-16 code units.
    pub column: u32,
    /// Path of the element with the qualified names of the XML and the
    /// one-based position among siblings of the same name, for example
    /// `/rsm:CrossIndustryInvoice[1]/rsm:ExchangedDocument[1]/ram:ID[1]`.
    /// A value of an attribute adds `/@name`.
    pub path: String,
}

/// A value of an element, or of an attribute, which has the location of
/// its element.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Value {
    /// The value without surrounding white space; dates of the CII format
    /// 102 (YYYYMMDD) as YYYY-MM-DD.
    pub value: String,
    /// The original character data, with its references resolved.
    pub text: String,
    pub location: Location,
}

/// An amount and its `currencyID`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Amount {
    pub value: Value,
    pub currency: Option<Value>,
}

/// A quantity and its unit of measure.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Quantity {
    pub value: Value,
    pub unit_code: Option<Value>,
}

/// An identifier and its scheme, for example a GLN and `0088`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Identifier {
    pub value: Value,
    pub scheme: Option<Value>,
}

/// An item classification identifier (BT-158) with its list as scheme and
/// the version of the list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Classification {
    pub value: Value,
    pub scheme: Option<Value>,
    pub scheme_version: Option<Value>,
}

/// A date and, in CII, its format code.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Date {
    pub value: Value,
    pub format: Option<Value>,
}

/// A Base64 attachment of a supporting document.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BinaryObject {
    pub value: Value,
    pub mime_code: Option<Value>,
    pub filename: Option<Value>,
}

/// The syntax of EN 16931 that the XML uses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Syntax {
    /// Cross Industry Invoice: Factur-X, ZUGFeRD 2.x and XRechnung CII.
    Cii,
    UblInvoice,
    UblCreditNote,
}

/// A known profile, recognized by the specification identifier (BT-24).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    Minimum,
    BasicWl,
    Basic,
    En16931,
    Extended,
    XRechnung,
}

/// Postal address (BG-5, BG-8, BG-12, BG-15).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Address {
    pub line1: Option<Value>,
    pub line2: Option<Value>,
    pub line3: Option<Value>,
    pub city: Option<Value>,
    pub postal_code: Option<Value>,
    pub country_code: Option<Value>,
    pub subdivision: Option<Value>,
    pub location: Location,
}

/// Contact (BG-6, BG-9).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Contact {
    pub name: Option<Value>,
    pub telephone: Option<Value>,
    pub email: Option<Value>,
    pub location: Location,
}

/// A party: seller (BG-4), buyer (BG-7), payee (BG-10) or tax
/// representative of the seller (BG-11).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Party {
    pub name: Option<Value>,
    pub vat_id: Option<Value>,
    pub tax_registration_id: Option<Value>,
    /// Party identifiers (BT-29, BT-46, BT-60).
    pub ids: Vec<Identifier>,
    pub trading_name: Option<Value>,
    pub legal_registration_id: Option<Identifier>,
    /// Additional legal information (BT-33).
    pub additional_legal_information: Option<Value>,
    pub electronic_address: Option<Identifier>,
    pub address: Option<Address>,
    pub contact: Option<Contact>,
    pub location: Location,
}

/// Invoice note (BG-1). UBL has no subject code.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Note {
    pub subject_code: Option<Value>,
    pub content: Option<Value>,
    pub location: Location,
}

/// Preceding invoice reference (BG-3).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PrecedingInvoice {
    pub number: Option<Value>,
    pub issue_date: Option<Date>,
    pub location: Location,
}

/// Additional supporting document (BG-24).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SupportingDocument {
    pub id: Option<Value>,
    pub description: Option<Value>,
    /// External document location (BT-124).
    pub uri: Option<Value>,
    pub attachment: Option<BinaryObject>,
    pub location: Location,
}

/// Invoicing period of the document (BG-14) or of a line (BG-26).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Period {
    pub start: Option<Date>,
    pub end: Option<Date>,
    pub location: Location,
}

/// Delivery information (BG-13) with the deliver-to address (BG-15).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Delivery {
    pub party_name: Option<Value>,
    pub location_id: Option<Identifier>,
    pub date: Option<Date>,
    pub address: Option<Address>,
    pub location: Location,
}

/// Credit transfer (BG-17).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CreditTransfer {
    /// Payment account identifier, for example an IBAN (BT-84).
    pub account_id: Option<Value>,
    pub account_name: Option<Value>,
    /// Payment service provider identifier, for example a BIC (BT-86).
    pub provider_id: Option<Value>,
}

/// Payment card information (BG-18).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PaymentCard {
    pub number: Option<Value>,
    pub holder_name: Option<Value>,
}

/// Direct debit (BG-19).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DirectDebit {
    pub mandate_reference: Option<Value>,
    /// Bank assigned creditor identifier (BT-90).
    pub creditor_id: Option<Value>,
    pub debited_account_id: Option<Value>,
}

/// One payment means of the XML with its type code (BT-81).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PaymentMeans {
    pub type_code: Option<Value>,
    /// Payment means text (BT-82).
    pub information: Option<Value>,
    pub credit_transfer: Option<CreditTransfer>,
    pub card: Option<PaymentCard>,
    pub location: Location,
}

/// Payment instructions (BG-16).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Payment {
    pub means: Vec<PaymentMeans>,
    /// Remittance information (BT-83).
    pub remittance_information: Option<Value>,
    pub direct_debit: Option<DirectDebit>,
}

/// VAT category with the tax scheme or type code of the syntax.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Tax {
    pub category: Option<Value>,
    pub rate: Option<Value>,
    pub exemption_reason: Option<Value>,
    pub exemption_reason_code: Option<Value>,
    pub scheme: Option<Value>,
    pub location: Location,
}

/// Allowance or charge of the document (BG-20, BG-21) or of a line (BG-27,
/// BG-28). An indicator other than `true` or `1` counts as an allowance.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AllowanceCharge {
    pub charge_indicator: Option<Value>,
    pub amount: Option<Amount>,
    pub base_amount: Option<Amount>,
    pub percentage: Option<Value>,
    pub reason: Option<Value>,
    pub reason_code: Option<Value>,
    pub tax: Option<Tax>,
    pub location: Location,
}

/// VAT breakdown (BG-23).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TaxSubtotal {
    pub tax: Option<Tax>,
    pub taxable_amount: Option<Amount>,
    pub tax_amount: Option<Amount>,
    pub location: Location,
}

/// Document totals (BG-22).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Totals {
    pub line_net_amount: Option<Amount>,
    pub allowance_total: Option<Amount>,
    pub charge_total: Option<Amount>,
    pub tax_exclusive: Option<Amount>,
    pub tax_total: Option<Amount>,
    /// Invoice total VAT amount in the VAT accounting currency (BT-111).
    pub tax_total_in_tax_currency: Option<Amount>,
    pub tax_inclusive: Option<Amount>,
    pub prepaid_amount: Option<Amount>,
    pub rounding_amount: Option<Amount>,
    pub payable_amount: Option<Amount>,
}

/// Price details of a line (BG-29).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Price {
    pub net_price: Option<Amount>,
    /// Item price discount (BT-147).
    pub discount: Option<Amount>,
    pub gross_price: Option<Amount>,
    pub base_quantity: Option<Quantity>,
}

/// Item attribute (BG-32).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemAttribute {
    pub name: Option<Value>,
    pub value: Option<Value>,
    pub location: Location,
}

/// Item information (BG-31).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Item {
    pub name: Option<Value>,
    pub description: Option<Value>,
    pub seller_id: Option<Value>,
    pub buyer_id: Option<Value>,
    pub standard_id: Option<Identifier>,
    pub classifications: Vec<Classification>,
    pub origin_country: Option<Value>,
    pub attributes: Vec<ItemAttribute>,
    pub location: Location,
}

/// Invoice line (BG-25).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Line {
    pub id: Option<Value>,
    pub note: Option<Value>,
    /// Invoice line object identifier (BT-128).
    pub object_id: Option<Identifier>,
    pub quantity: Option<Quantity>,
    pub net_amount: Option<Amount>,
    pub order_line_reference: Option<Value>,
    pub buyer_accounting_reference: Option<Value>,
    pub period: Option<Period>,
    pub allowances: Vec<AllowanceCharge>,
    pub charges: Vec<AllowanceCharge>,
    pub price: Price,
    /// Line VAT information (BG-30).
    pub tax: Option<Tax>,
    pub item: Option<Item>,
    pub location: Location,
}

/// The business data of an electronic invoice. Values are not checked
/// against the rules of the profile. A group that one element holds is
/// absent without it; repeated groups are in the order of the XML.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invoice {
    pub syntax: Syntax,
    /// None for an unknown specification identifier.
    pub profile: Option<Profile>,
    /// Specification identifier (BT-24).
    pub specification_id: Option<Value>,
    /// Business process type (BT-23).
    pub business_process_id: Option<Value>,
    pub number: Option<Value>,
    /// Invoice type code (BT-3).
    pub type_code: Option<Value>,
    pub issue_date: Option<Date>,
    /// Payment due date (BT-9).
    pub due_date: Option<Date>,
    /// Invoice currency code (BT-5).
    pub currency: Option<Value>,
    /// VAT accounting currency code (BT-6).
    pub tax_currency: Option<Value>,
    pub tax_point_date: Option<Date>,
    pub tax_point_date_code: Option<Value>,
    /// Buyer reference (BT-10), in Germany the Leitweg-ID.
    pub buyer_reference: Option<Value>,
    pub project_reference: Option<Value>,
    pub contract_reference: Option<Value>,
    pub purchase_order_reference: Option<Value>,
    pub sales_order_reference: Option<Value>,
    pub receiving_advice_reference: Option<Value>,
    pub despatch_advice_reference: Option<Value>,
    pub tender_or_lot_reference: Option<Value>,
    /// Invoiced object identifier (BT-18).
    pub invoiced_object_id: Option<Identifier>,
    /// Buyer accounting reference (BT-19).
    pub buyer_accounting_reference: Option<Value>,
    /// Payment terms (BT-20).
    pub payment_terms: Option<Value>,
    pub notes: Vec<Note>,
    pub preceding_invoices: Vec<PrecedingInvoice>,
    pub seller: Option<Party>,
    pub buyer: Option<Party>,
    pub payee: Option<Party>,
    pub tax_representative: Option<Party>,
    pub delivery: Option<Delivery>,
    pub invoicing_period: Option<Period>,
    pub payment: Payment,
    pub allowances: Vec<AllowanceCharge>,
    pub charges: Vec<AllowanceCharge>,
    pub totals: Totals,
    pub tax_breakdown: Vec<TaxSubtotal>,
    pub supporting_documents: Vec<SupportingDocument>,
    pub lines: Vec<Line>,
    pub location: Location,
}
