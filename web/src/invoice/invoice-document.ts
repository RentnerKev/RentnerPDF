// The page of `<InvoiceDocument>`, for both JSX runtimes. The measures are
// those of form B of DIN 5008: the address of the buyer is in the window of
// an envelope, 45 mm below the top of the page and 25 mm from its left edge.
import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { formatInvoiceDate, localeOf } from './format.ts'
import { invoiceLabels } from './labels.ts'
import { paymentCode } from './payment-code.ts'
import {
    invoiceAddressLines,
    lineTable,
    noteLines,
    partyLines,
    paymentLines,
    referenceFields,
    titleText,
    totalsTable,
} from './presentation.ts'
import type {
    CreateInvoicePart,
    InvoiceDocumentProps,
} from './Types/invoice-document.types.ts'
import type { InvoiceModelPresentation } from './Types/presentation.types.ts'

const en = {
    date: 'Date',
    reference: 'Your reference',
    vatId: 'Our VAT ID',
    taxRegistrationId: 'Our tax ID',
    legalRegistrationId: 'Our company ID',
    buyerVatId: 'Your VAT ID',
    buyerRegistrationId: 'Your company ID',
    pay: 'Pay with your banking app',
}

const de: typeof en = {
    date: 'Datum',
    reference: 'Ihre Referenz',
    vatId: 'Unsere USt-IdNr.',
    taxRegistrationId: 'Unsere Steuernummer',
    legalRegistrationId: 'Unsere Register-Nr.',
    buyerVatId: 'Ihre USt-IdNr.',
    buyerRegistrationId: 'Ihre Register-Nr.',
    pay: 'Bezahlen per Banking-App',
}

/** The countries whose buyers get a German invoice by default. */
const german: ReadonlySet<string> = new Set(['DE', 'AT', 'LI'])

function classes(defaults: string, own: string | undefined): string {
    return own === undefined ? defaults : `${defaults} ${own}`
}

/** The data at the right of the address, each value with its name. */
function dataFields(
    presentation: InvoiceModelPresentation,
): [string, string][] {
    const { invoice, locale } = presentation
    const labels = invoiceLabels(locale)
    const texts = labels.language === 'de' ? de : en
    const { seller, buyer, deliveryDate } = invoice
    const { contact } = seller
    const fields: (readonly [string, string | undefined])[] = [
        [texts.date, formatInvoiceDate(locale, invoice.issueDate)],
        [
            labels.deliveryDate,
            deliveryDate && formatInvoiceDate(locale, deliveryDate),
        ],
        [texts.reference, invoice.buyerReference],
        ...referenceFields(presentation),
        [texts.buyerVatId, buyer.vatId],
        [texts.buyerRegistrationId, buyer.legalRegistrationId],
        [texts.vatId, seller.vatId],
        [texts.taxRegistrationId, seller.taxRegistrationId],
        [texts.legalRegistrationId, seller.legalRegistrationId],
        [
            labels.contact,
            contact &&
                [contact.name, contact.telephone, contact.email]
                    .filter(Boolean)
                    .join('\n'),
        ],
    ]
    return fields.flatMap(([name, value]) => (value ? [[name, value]] : []))
}

/** The document that `<InvoiceDocument>` renders, made of the parts of `create`. */
export function invoicePages<TNode>(
    {
        invoice,
        profile,
        lang = german.has(invoice.buyer.address.countryCode) ? 'de' : 'en',
        letterhead,
        logo,
        intro,
        outro,
        className,
        classNames = {},
        ...attributes
    }: InvoiceDocumentProps<TNode>,
    create: CreateInvoicePart<TNode>,
): TNode {
    const presentation = { invoice, locale: localeOf(lang) }
    const labels = invoiceLabels(presentation.locale)
    const title = titleText(presentation)
    const { seller, buyer, delivery } = invoice
    const sender = [
        seller.name,
        ...invoiceAddressLines(presentation, seller.address),
    ]

    function lines(
        textClasses: string,
        texts: readonly string[],
    ): TNode | null {
        return texts.length === 0
            ? null
            : create(
                  'View',
                  { className: textClasses },
                  ...texts.map((text) => create('Text', {}, text)),
              )
    }

    /** Text or elements of the application, such as `isPaid && 'Paid'`. */
    function own(content: TNode | undefined): TNode | null {
        if (
            content === undefined ||
            content === null ||
            typeof content === 'boolean' ||
            content === ''
        )
            return null
        return create(
            'View',
            { className: 'mt-[5mm]' },
            typeof content === 'string' || typeof content === 'number'
                ? create('Text', {}, String(content))
                : content,
        )
    }

    /** The first 30 mm of the first page, without a letterhead. */
    function head(): TNode {
        const [name = '', ...address] = sender
        return create(
            'View',
            { className: 'flex h-[30mm] flex-row justify-between' },
            create(
                'View',
                { className: 'w-[100mm]' },
                create('Text', { className: 'text-[14pt] font-bold' }, name),
                lines('text-[8pt] text-gray-600', address),
            ),
            logo === undefined
                ? null
                : create('View', {
                      background: logo,
                      role: 'figure',
                      alt: name,
                      className:
                          'h-[20mm] w-[60mm] bg-contain bg-right-top bg-no-repeat',
                  }),
        )
    }

    /** The window of the envelope, and the data of the invoice beside it. */
    function addressWindow(): TNode {
        return create(
            'View',
            { className: 'flex min-h-[45mm] flex-row justify-between' },
            create(
                'View',
                { className: 'w-[80mm]' },
                create(
                    'View',
                    {
                        className:
                            'flex h-[17.7mm] flex-col justify-end pb-[1.5mm]',
                    },
                    create(
                        'Text',
                        { className: 'text-[7pt] text-gray-600' },
                        sender.join(' · '),
                    ),
                ),
                lines(
                    'leading-[4.5mm]',
                    [
                        buyer.name,
                        buyer.contact?.name ?? '',
                        ...invoiceAddressLines(presentation, buyer.address),
                    ].filter(Boolean),
                ),
            ),
            create(
                'View',
                { className: 'w-[75mm] pt-[5mm] text-[9pt] wrap-anywhere' },
                ...dataFields(presentation).map(([name, value]) =>
                    create(
                        'View',
                        { className: 'flex flex-row gap-[2mm]' },
                        create(
                            'Text',
                            { className: 'w-[36mm] shrink-0 text-gray-600' },
                            name,
                        ),
                        create('Text', { className: 'flex-1' }, value),
                    ),
                ),
            ),
        )
    }

    function deliveryAddress(): TNode | null {
        if (delivery === undefined) return null
        const [name, ...address] = partyLines(presentation, {
            party: 'delivery',
        })
        return create(
            'Text',
            { className: 'mt-[2mm]' },
            `${name}: ${address.join(', ')}`,
        )
    }

    function payment(): TNode | null {
        const terms = paymentLines(presentation)
        const code = paymentCode(presentation)
        if (code === undefined) return lines('mt-[6mm]', terms)
        return create(
            'View',
            {
                className:
                    'mt-[6mm] flex flex-row items-center gap-[5mm] break-inside-avoid',
            },
            create('QrCode', { ...code, className: 'w-[30mm] shrink-0' }),
            create(
                'View',
                { className: 'flex-1' },
                create(
                    'Text',
                    { className: 'font-bold' },
                    (labels.language === 'de' ? de : en).pay,
                ),
                ...terms.map((text) => create('Text', {}, text)),
            ),
        )
    }

    const documentAttributes: DocumentAttributes = {
        ...attributes,
        title: attributes.title ?? title,
        author: attributes.author ?? seller.name,
        lang,
    }
    return create(
        'Document',
        { ...documentAttributes, eInvoice: { invoice, profile } },
        create(
            'Page',
            {
                size: 'A4',
                letterhead,
                className: classes(
                    `pr-[20mm] pl-[25mm] text-[10pt] ${
                        letterhead === undefined
                            ? 'pt-[15mm] pb-[12mm]'
                            : 'pt-[45mm] pb-[30mm]'
                    }`,
                    className,
                ),
            },
            letterhead === undefined ? head() : null,
            addressWindow(),
            create(
                'Text',
                {
                    role: 'h1',
                    className: classes(
                        'mt-[8mm] text-[14pt] font-bold',
                        classNames.title,
                    ),
                },
                title ?? '',
            ),
            deliveryAddress(),
            own(intro),
            create('Table', {
                ...lineTable(presentation, {
                    className: classes('mt-[5mm] text-[9pt]', classNames.lines),
                    cellClassName:
                        'border-b border-gray-300 px-[1.5mm] py-[1.5mm]',
                }),
                headerClassName: classes('font-bold', classNames.header),
            }),
            create(
                'View',
                { className: 'mt-[3mm] break-inside-avoid' },
                create('Table', {
                    ...totalsTable(presentation, {
                        className: classes(
                            'ml-auto w-[85mm]',
                            classNames.totals,
                        ),
                        cellClassName: 'px-[1.5mm] py-[0.8mm]',
                    }),
                    rowClassName: 'last:font-bold',
                }),
            ),
            payment(),
            lines('mt-[5mm]', noteLines(presentation)),
            own(outro),
            create(
                'Footer',
                {
                    className: `mt-[4mm] flex flex-row gap-[5mm] text-[7.5pt] text-gray-600 ${
                        letterhead === undefined
                            ? 'border-t border-gray-300 pt-[2mm]'
                            : ''
                    }`,
                },
                create(
                    'Text',
                    { className: 'flex-1' },
                    letterhead === undefined ? sender.join(' · ') : '',
                ),
                create(
                    'Text',
                    { className: 'shrink-0' },
                    `${title} · ${labels.page} `,
                    create('PageNumber', {}),
                    ` ${labels.of} `,
                    create('TotalPages', {}),
                ),
            ),
        ),
    )
}
