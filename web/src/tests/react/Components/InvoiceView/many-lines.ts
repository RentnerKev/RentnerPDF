// A CII invoice with many line items; every 50th line has a description.

function line(number: number) {
    return (
        `<ram:IncludedSupplyChainTradeLineItem>` +
        `<ram:AssociatedDocumentLineDocument><ram:LineID>${number}</ram:LineID></ram:AssociatedDocumentLineDocument>` +
        `<ram:SpecifiedTradeProduct><ram:Name>Item ${number}</ram:Name>` +
        (number % 50 === 0
            ? `<ram:Description>Batch ${number / 50}</ram:Description>`
            : '') +
        `</ram:SpecifiedTradeProduct>` +
        `<ram:SpecifiedLineTradeAgreement><ram:NetPriceProductTradePrice><ram:ChargeAmount>1.50</ram:ChargeAmount></ram:NetPriceProductTradePrice></ram:SpecifiedLineTradeAgreement>` +
        `<ram:SpecifiedLineTradeDelivery><ram:BilledQuantity unitCode="C62">2</ram:BilledQuantity></ram:SpecifiedLineTradeDelivery>` +
        `<ram:SpecifiedLineTradeSettlement><ram:ApplicableTradeTax><ram:TypeCode>VAT</ram:TypeCode><ram:CategoryCode>S</ram:CategoryCode><ram:RateApplicablePercent>19</ram:RateApplicablePercent></ram:ApplicableTradeTax>` +
        `<ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>3.00</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation></ram:SpecifiedLineTradeSettlement>` +
        `</ram:IncludedSupplyChainTradeLineItem>`
    )
}

export function manyLinesInvoice(count: number): string {
    return (
        `<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">` +
        `<rsm:ExchangedDocument><ram:ID>RE-2026-${count}</ram:ID><ram:TypeCode>380</ram:TypeCode></rsm:ExchangedDocument>` +
        `<rsm:SupplyChainTradeTransaction>` +
        Array.from({ length: count }, (_, index) => line(index + 1)).join('') +
        `<ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>` +
        `<ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:LineTotalAmount>${(count * 3).toFixed(2)}</ram:LineTotalAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>` +
        `</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction></rsm:CrossIndustryInvoice>`
    )
}
