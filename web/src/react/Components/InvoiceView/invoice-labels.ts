// German and English labels that invoices print beside their values, in the
// folded text of the pages: lower case, `ß` as `ss`. An `_` stands for
// optional spaces. A label that can name several values, such as "Total"
// for the total with VAT and the amount due, lists them all.
import type {
    InvoiceLabel,
    InvoiceLabelTarget,
} from './Types/invoice-comparison.types.ts'

function label(
    source: string,
    names: readonly InvoiceLabelTarget[],
    isGeneric?: true,
): InvoiceLabel {
    return {
        pattern: new RegExp(source.replaceAll('_', '[ \\u202f]*'), 'gu'),
        names,
        ...(isGeneric && { isGeneric }),
    }
}

const taxWords = '(?:ust|mwst|umsatzsteuer|mehrwertsteuer|vat|tax)'

export const invoiceLabels: readonly InvoiceLabel[] = [
    // Invoice number
    label(
        '(?:rechnungs|gutschrifts|beleg)-?_?(?:nummer|nr\\.?|no\\.?)|(?:rechnung|gutschrift|beleg)_(?:nr\\.?|no\\.?|nummer)|(?:invoice|credit_note)_(?:number|no\\.?|nr\\.?|#)',
        ['number'],
    ),
    label('rechnung|gutschrift|invoice|credit_note', ['number'], true),
    // Dates
    label(
        '(?:rechnungs|gutschrifts|beleg|ausstellungs)datum|datum_der_rechnung|(?:invoice|credit_note|issue)_date|date_of_(?:issue|invoice)|issued_on',
        ['issueDate'],
    ),
    label('datum|date', ['issueDate'], true),
    label(
        'fälligkeits?datum|fälligkeit|fällig(?:_(?:am|bis|zum))?|zahlbar_(?:bis|zum)(?:_zum)?|zahlungsziel|zu_zahlen_bis|(?:payment_)?due_date|payment_due|due_(?:on|by)|pay(?:able)?_(?:by|until)',
        ['dueDate'],
    ),
    label('due', ['dueDate'], true),
    // Identifiers of the parties and the account
    label(
        'ust\\.?-?_?id(?:ent)?(?:-?_?nr\\.?)?|umsatzsteuer-?_?id(?:entifikations)?(?:-?_?(?:nummer|nr\\.?))?|vat_(?:id|reg(?:istration|\\.)?_?(?:no\\.?|number|nr\\.?)|no\\.?|number)|vat-id',
        ['vatId'],
    ),
    label('iban', ['iban']),
    // Totals
    label(
        'zahlbetrag|zu_zahlen(?:der_betrag)?|noch_zu_zahlen|offener_betrag|restbetrag|amount_(?:due|payable)|balance_due|total_due|payable_amount|amount_to_pay',
        ['payable'],
    ),
    label(
        `summe_inkl\\.?_${taxWords}\\.?|(?:gesamt|rechnungs)betrag_(?:inkl\\.?|brutto)|brutto(?:betrag|summe)|summe_brutto|gesamt_brutto|total_(?:including|incl\\.?|with)_${taxWords}|gross_(?:total|amount)|total_gross`,
        ['taxInclusive'],
    ),
    label('brutto', ['taxInclusive'], true),
    label(
        'gesamtbetrag|rechnungsbetrag|endbetrag|gesamtsumme|endsumme|rechnungssumme|invoice_total|grand_total|total_amount',
        ['taxInclusive', 'payable'],
    ),
    label('total|gesamt|summe', ['taxInclusive', 'payable'], true),
    label(
        `summe_(?:ohne|exkl\\.?)_${taxWords}\\.?|(?:gesamt|summe)_netto|netto(?:summe|gesamt)|total_(?:excluding|excl\\.?|without)_${taxWords}|total_net|net_total`,
        ['taxExclusive'],
    ),
    label('zwischensumme|sub_?total|nettobetrag|net_amount', [
        'lineNet',
        'taxExclusive',
        'taxableAmount',
    ]),
    label('netto|net', ['lineNet', 'taxExclusive', 'taxableAmount'], true),
    label(
        'positionssumme|summe_(?:der_)?positionen|warenwert|line_(?:subtotal|total)|sum_of_(?:line_net_amounts|lines)|items?_total',
        ['lineNet'],
    ),
    label(
        '(?:summe_)?(?:nachlässe|rabatte|abzüge)|gesamtrabatt|total_(?:allowances|discounts?)',
        ['allowances'],
    ),
    label('rabatt|nachlass|allowances|discounts?', ['allowances'], true),
    label('(?:summe_)?zuschläge|total_(?:charges|surcharges?)', ['charges']),
    label('zuschlag|charges|surcharges?', ['charges'], true),
    label(
        'bereits_(?:gezahlt|bezahlt)|(?:geleistete_)?anzahlung(?:en)?|vorauszahlung(?:en)?|abschlagszahlung(?:en)?|prepaid(?:_amount)?|(?:amount_)?paid_in_advance|already_paid|amount_paid',
        ['prepaid'],
    ),
    label('paid|deposit|gezahlt|bezahlt', ['prepaid'], true),
    label('rundung(?:sbetrag)?|rounding(?:_amount)?', ['rounding']),
    // VAT
    label(
        `(?:ust|mwst)\\.?_gesamt|summe_${taxWords}\\.?|(?:umsatz|mehrwert)steuer_gesamt|gesamt_(?:ust|mwst)\\.?|total_(?:vat|tax)|(?:vat|tax)_total`,
        ['taxTotal'],
    ),
    label(
        `(?:zzgl\\.?|plus)_(?:\\d{1,2}(?:[.,]\\d{1,2})?_?%_?)?${taxWords}\\.?`,
        ['taxTotal', 'taxAmount', 'rate'],
    ),
    label(
        `${taxWords}\\.?|steuer(?:betrag)?`,
        ['taxTotal', 'taxAmount', 'rate'],
        true,
    ),
    label('steuersatz|(?:ust|mwst)-?_?satz|(?:vat|tax)_rate', ['rate']),
    label(
        'bemessungsgrundlage|steuerpflichtiger_betrag|taxable_amount|tax_bas(?:e|is)',
        ['taxableAmount'],
    ),
]
