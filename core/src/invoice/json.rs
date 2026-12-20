//! The JSON of a reading for `readXmlInvoice()`: camelCase names and every
//! field of the TypeScript model, an absent value as `null`, which the
//! loader turns into `undefined`.

use std::fmt::Write as _;

use super::model::{
    Address, AllowanceCharge, Amount, BinaryObject, Classification, Contact, CreditTransfer, Date,
    Delivery, DirectDebit, Identifier, Invoice, Item, ItemAttribute, Line, Location, Note, Party,
    Payment, PaymentCard, PaymentMeans, Period, PrecedingInvoice, Price, Profile, Quantity,
    SupportingDocument, Syntax, Tax, TaxSubtotal, Totals, Value,
};
use super::{Reading, Reason, Unreadable};

/// A type that the JSON has as an object.
pub(super) trait Fields {
    fn fields(&self, object: &mut Object<'_>);
}

pub(super) struct Object<'a> {
    out: &'a mut String,
    empty: bool,
}

impl Object<'_> {
    pub(super) fn key(&mut self, name: &str) {
        if !self.empty {
            self.out.push(',');
        }
        self.empty = false;
        string(self.out, name);
        self.out.push(':');
    }

    pub(super) fn string(&mut self, name: &str, value: &str) {
        self.key(name);
        string(self.out, value);
    }

    pub(super) fn null(&mut self, name: &str) {
        self.key(name);
        self.out.push_str("null");
    }

    pub(super) fn boolean(&mut self, name: &str, value: bool) {
        self.key(name);
        self.out.push_str(if value { "true" } else { "false" });
    }

    /// A list of strings.
    pub(super) fn strings(&mut self, name: &str, values: &[&str]) {
        self.key(name);
        self.out.push('[');
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                self.out.push(',');
            }
            string(self.out, value);
        }
        self.out.push(']');
    }

    pub(super) fn number(&mut self, name: &str, value: u32) {
        self.key(name);
        let _ = write!(self.out, "{value}");
    }

    pub(super) fn object<T: Fields>(&mut self, name: &str, value: &T) {
        self.key(name);
        object(self.out, value);
    }

    pub(super) fn optional<T: Fields>(&mut self, name: &str, value: Option<&T>) {
        match value {
            Some(value) => self.object(name, value),
            None => {
                self.key(name);
                self.out.push_str("null");
            }
        }
    }

    pub(super) fn list<T: Fields>(&mut self, name: &str, values: &[T]) {
        self.key(name);
        self.out.push('[');
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                self.out.push(',');
            }
            object(self.out, value);
        }
        self.out.push(']');
    }
}

pub(super) fn object<T: Fields + ?Sized>(out: &mut String, value: &T) {
    out.push('{');
    value.fields(&mut Object { out, empty: true });
    out.push('}');
}

pub(super) fn string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if u32::from(character) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(character));
            }
            character => out.push(character),
        }
    }
    out.push('"');
}

/// Writes the fields of a group: the values in order, then the location.
macro_rules! fields {
    ($type:ty { $($kind:ident $name:literal => $field:ident),* $(,)? } $($location:ident)?) => {
        impl Fields for $type {
            fn fields(&self, object: &mut Object<'_>) {
                $(fields!(@$kind object, $name, self.$field);)*
                $(self.$location.fields(object);)?
            }
        }
    };
    (@value $object:ident, $name:literal, $value:expr) => {
        $object.optional($name, $value.as_ref())
    };
    (@object $object:ident, $name:literal, $value:expr) => {
        $object.object($name, &$value)
    };
    (@list $object:ident, $name:literal, $value:expr) => {
        $object.list($name, &$value)
    };
}

impl Fields for Location {
    fn fields(&self, object: &mut Object<'_>) {
        object.number("line", self.line);
        object.number("column", self.column);
        object.string("path", &self.path);
    }
}

impl Fields for Value {
    fn fields(&self, object: &mut Object<'_>) {
        object.string("value", &self.value);
        object.string("text", &self.text);
        self.location.fields(object);
    }
}

fields!(Amount { value "currency" => currency } value);
fields!(Quantity { value "unitCode" => unit_code } value);
fields!(Identifier { value "scheme" => scheme } value);
fields!(Classification {
    value "scheme" => scheme,
    value "schemeVersion" => scheme_version,
} value);
fields!(Date { value "format" => format } value);
fields!(BinaryObject {
    value "mimeCode" => mime_code,
    value "filename" => filename,
} value);
fields!(Address {
    value "line1" => line1,
    value "line2" => line2,
    value "line3" => line3,
    value "city" => city,
    value "postalCode" => postal_code,
    value "countryCode" => country_code,
    value "subdivision" => subdivision,
} location);
fields!(Contact {
    value "name" => name,
    value "telephone" => telephone,
    value "email" => email,
} location);
fields!(Party {
    value "name" => name,
    value "vatId" => vat_id,
    value "taxRegistrationId" => tax_registration_id,
    list "ids" => ids,
    value "tradingName" => trading_name,
    value "legalRegistrationId" => legal_registration_id,
    value "additionalLegalInformation" => additional_legal_information,
    value "electronicAddress" => electronic_address,
    value "address" => address,
    value "contact" => contact,
} location);
fields!(Note {
    value "subjectCode" => subject_code,
    value "content" => content,
} location);
fields!(PrecedingInvoice {
    value "number" => number,
    value "issueDate" => issue_date,
} location);
fields!(SupportingDocument {
    value "id" => id,
    value "description" => description,
    value "uri" => uri,
    value "attachment" => attachment,
} location);
fields!(Period {
    value "start" => start,
    value "end" => end,
} location);
fields!(Delivery {
    value "partyName" => party_name,
    value "locationId" => location_id,
    value "date" => date,
    value "address" => address,
} location);
fields!(CreditTransfer {
    value "accountId" => account_id,
    value "accountName" => account_name,
    value "providerId" => provider_id,
});
fields!(PaymentCard {
    value "number" => number,
    value "holderName" => holder_name,
});
fields!(DirectDebit {
    value "mandateReference" => mandate_reference,
    value "creditorId" => creditor_id,
    value "debitedAccountId" => debited_account_id,
});
fields!(PaymentMeans {
    value "typeCode" => type_code,
    value "information" => information,
    value "creditTransfer" => credit_transfer,
    value "card" => card,
} location);
fields!(Payment {
    list "means" => means,
    value "remittanceInformation" => remittance_information,
    value "directDebit" => direct_debit,
});
fields!(Tax {
    value "category" => category,
    value "rate" => rate,
    value "exemptionReason" => exemption_reason,
    value "exemptionReasonCode" => exemption_reason_code,
    value "scheme" => scheme,
} location);
fields!(AllowanceCharge {
    value "chargeIndicator" => charge_indicator,
    value "amount" => amount,
    value "baseAmount" => base_amount,
    value "percentage" => percentage,
    value "reason" => reason,
    value "reasonCode" => reason_code,
    value "tax" => tax,
} location);
fields!(TaxSubtotal {
    value "tax" => tax,
    value "taxableAmount" => taxable_amount,
    value "taxAmount" => tax_amount,
} location);
fields!(Totals {
    value "lineNetAmount" => line_net_amount,
    value "allowanceTotal" => allowance_total,
    value "chargeTotal" => charge_total,
    value "taxExclusive" => tax_exclusive,
    value "taxTotal" => tax_total,
    value "taxTotalInTaxCurrency" => tax_total_in_tax_currency,
    value "taxInclusive" => tax_inclusive,
    value "prepaidAmount" => prepaid_amount,
    value "roundingAmount" => rounding_amount,
    value "payableAmount" => payable_amount,
});
fields!(Price {
    value "netPrice" => net_price,
    value "discount" => discount,
    value "grossPrice" => gross_price,
    value "baseQuantity" => base_quantity,
});
fields!(ItemAttribute {
    value "name" => name,
    value "value" => value,
} location);
fields!(Item {
    value "name" => name,
    value "description" => description,
    value "sellerId" => seller_id,
    value "buyerId" => buyer_id,
    value "standardId" => standard_id,
    list "classifications" => classifications,
    value "originCountry" => origin_country,
    list "attributes" => attributes,
} location);
fields!(Line {
    value "id" => id,
    value "note" => note,
    value "objectId" => object_id,
    value "quantity" => quantity,
    value "netAmount" => net_amount,
    value "orderLineReference" => order_line_reference,
    value "buyerAccountingReference" => buyer_accounting_reference,
    value "period" => period,
    list "allowances" => allowances,
    list "charges" => charges,
    object "price" => price,
    value "tax" => tax,
    value "item" => item,
} location);

impl Fields for Invoice {
    fn fields(&self, object: &mut Object<'_>) {
        object.string("syntax", syntax(self.syntax));
        match self.profile {
            Some(profile) => object.string("profile", self::profile(profile)),
            None => object.optional::<Value>("profile", None),
        }
        object.optional("specificationId", self.specification_id.as_ref());
        object.optional("businessProcessId", self.business_process_id.as_ref());
        object.optional("number", self.number.as_ref());
        object.optional("typeCode", self.type_code.as_ref());
        object.optional("issueDate", self.issue_date.as_ref());
        object.optional("dueDate", self.due_date.as_ref());
        object.optional("currency", self.currency.as_ref());
        object.optional("taxCurrency", self.tax_currency.as_ref());
        object.optional("taxPointDate", self.tax_point_date.as_ref());
        object.optional("taxPointDateCode", self.tax_point_date_code.as_ref());
        object.optional("buyerReference", self.buyer_reference.as_ref());
        object.optional("projectReference", self.project_reference.as_ref());
        object.optional("contractReference", self.contract_reference.as_ref());
        object.optional(
            "purchaseOrderReference",
            self.purchase_order_reference.as_ref(),
        );
        object.optional("salesOrderReference", self.sales_order_reference.as_ref());
        object.optional(
            "receivingAdviceReference",
            self.receiving_advice_reference.as_ref(),
        );
        object.optional(
            "despatchAdviceReference",
            self.despatch_advice_reference.as_ref(),
        );
        object.optional(
            "tenderOrLotReference",
            self.tender_or_lot_reference.as_ref(),
        );
        object.optional("invoicedObjectId", self.invoiced_object_id.as_ref());
        object.optional(
            "buyerAccountingReference",
            self.buyer_accounting_reference.as_ref(),
        );
        object.optional("paymentTerms", self.payment_terms.as_ref());
        object.list("notes", &self.notes);
        object.list("precedingInvoices", &self.preceding_invoices);
        object.optional("seller", self.seller.as_ref());
        object.optional("buyer", self.buyer.as_ref());
        object.optional("payee", self.payee.as_ref());
        object.optional("taxRepresentative", self.tax_representative.as_ref());
        object.optional("delivery", self.delivery.as_ref());
        object.optional("invoicingPeriod", self.invoicing_period.as_ref());
        object.object("payment", &self.payment);
        object.list("allowances", &self.allowances);
        object.list("charges", &self.charges);
        object.object("totals", &self.totals);
        object.list("taxBreakdown", &self.tax_breakdown);
        object.list("supportingDocuments", &self.supporting_documents);
        object.list("lines", &self.lines);
        self.location.fields(object);
    }
}

pub(super) fn syntax(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Cii => "cii",
        Syntax::UblInvoice => "ubl-invoice",
        Syntax::UblCreditNote => "ubl-credit-note",
    }
}

pub(super) fn profile(profile: Profile) -> &'static str {
    match profile {
        Profile::Minimum => "MINIMUM",
        Profile::BasicWl => "BASIC WL",
        Profile::Basic => "BASIC",
        Profile::En16931 => "EN 16931",
        Profile::Extended => "EXTENDED",
        Profile::XRechnung => "XRECHNUNG",
    }
}

pub(super) fn reason(reason: Reason) -> &'static str {
    match reason {
        Reason::Encoding => "encoding",
        Reason::Doctype => "doctype",
        Reason::Limit => "limit",
        Reason::Syntax => "syntax",
    }
}

impl Fields for Reading {
    fn fields(&self, object: &mut Object<'_>) {
        match self {
            Reading::Ready(invoice) => {
                object.string("status", "ready");
                object.object("invoice", invoice.as_ref());
            }
            Reading::Unsupported => object.string("status", "unsupported"),
            Reading::Unreadable(unreadable) => unreadable.fields(object),
        }
    }
}

impl Fields for Unreadable {
    fn fields(&self, object: &mut Object<'_>) {
        object.string("status", "unreadable");
        object.string("reason", reason(self.reason));
        object.string("message", &self.message);
        if let Some((line, column)) = self.position {
            object.number("line", line);
            object.number("column", column);
        }
        if let Some(encoding) = &self.encoding {
            object.string("encoding", encoding);
        }
    }
}

/// The JSON of a reading.
pub(super) fn reading(reading: &Reading) -> String {
    let mut out = String::new();
    object(&mut out, reading);
    out
}
