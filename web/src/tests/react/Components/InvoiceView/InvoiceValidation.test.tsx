/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceValidation,
} from '../../../../invoice/Types/xml-invoice-validation.types.ts'
import { validateXmlInvoice } from '../../../../invoice/validate-xml-invoice.ts'
import { createXmlInvoiceReport } from '../../../../invoice/xml-invoice-report.ts'
import { InvoiceView } from '../../../../react/Components/InvoiceView/InvoiceView.tsx'
import type { InvoiceValidationState } from '../../../../react/Components/InvoiceView/Types/invoice-validation.types.ts'
import type { PdfViewerLanguage } from '../../../../react/Components/PdfViewer/Types/viewer-language.types.ts'
import { viewerGerman } from '../../../../react/Components/PdfViewer/viewer-german.ts'
import { viewerParts } from '../../../../react/Components/PdfViewer/viewer-styles.ts'
import {
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'
import { withPageDocument } from '../../page-document.ts'
import {
    extendedXml,
    invalidXml,
    minimumXml,
    validXml,
    warningXml,
} from './invoice-validations.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

function byTag(element: HostElement, tag: string) {
    return element.findAll(({ tagName }) => tagName === tag)
}
function byPart(element: HostElement, part: string) {
    return element.findAll((child) =>
        (child.getAttribute('data-pdf-part') ?? '').split(' ').includes(part),
    )
}
function texts(elements: readonly HostElement[]) {
    return elements.map(({ textContent }) => textContent)
}

/** The validation section, once its code has loaded. */
function sectionOf(view: HostElement) {
    return byTag(view, 'SECTION').find(
        (section) =>
            byTag(section, 'H3').length === 1 &&
            byPart(section, 'invoiceValidationStatus').length === 1,
    )
}

interface ViewOptions {
    readonly validation?: InvoiceValidationState
    readonly unstyled?: boolean
    readonly nonce?: string
    readonly language?: PdfViewerLanguage
}

async function withValidationView(
    xml: string,
    options: ViewOptions,
    run: (
        section: HostElement,
        tools: {
            readonly view: HostElement
            readonly errors: readonly unknown[]
            readonly update: (options: ViewOptions) => Promise<void>
        },
    ) => Promise<void>,
): Promise<void> {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    const { invoice } = reading
    const errors: unknown[] = []
    function onError(error: unknown) {
        errors.push(error)
    }
    await withReactRoot(async (root, container) => {
        function render({ language, ...next }: ViewOptions) {
            return React.act(async () =>
                root.render(
                    <InvoiceView
                        part={viewerParts({}, undefined, undefined, language)}
                        invoice={invoice}
                        onError={onError}
                        {...next}
                    />,
                ),
            )
        }
        await render(options)
        if (options.validation)
            await screenOf(container).until(() => !!sectionOf(container))
        await run(sectionOf(container) ?? container, {
            view: container,
            errors,
            update: render,
        })
    })
}

/** A result with the file it checked, as the tab has it. */
function readyWith(
    result: XmlInvoiceValidation,
    xml = '',
): InvoiceValidationState {
    return {
        status: 'ready',
        result,
        file: { name: 'invoice.xml', xml: new Blob([xml]) },
        pdfName: 'RE-2026-0042.pdf',
    }
}

async function ready(xml: string): Promise<InvoiceValidationState> {
    return readyWith(await validateXmlInvoice(xml), xml)
}

clientTest('shows nothing of a validation that it was not given', async () => {
    await withValidationView(validXml(), {}, async (_, { view }) => {
        expect(sectionOf(view)).toBeUndefined()
        expect(byPart(view, 'invoiceValidationStatus')).toEqual([])
    })
})

clientTest('says that it validates, and what the check is', async () => {
    await withValidationView(
        validXml(),
        { validation: { status: 'validating' } },
        async (section, { view }) => {
            // Before the data that its findings point to.
            expect(texts(byTag(view, 'H3'))[0]).toBe('Validation')
            expect(texts(byPart(section, 'invoiceNote'))).toEqual([
                'A technical check of the XML against the rules of EN 16931 and, for XRechnung, of XRechnung 3.0.2. It is not a legal or tax assessment of the invoice.',
            ])
            const [status] = byPart(section, 'invoiceValidationStatus')
            expect(status?.getAttribute('role')).toBe('status')
            expect(status?.getAttribute('data-verdict')).toBe('validating')
            expect(status?.textContent).toBe('Validating the invoice…')
            expect(byTag(section, 'DETAILS')).toEqual([])
        },
    )
})

clientTest('shows a valid invoice with what was checked', async () => {
    await withValidationView(
        validXml(),
        { validation: await ready(validXml()) },
        async (section) => {
            const [status] = byPart(section, 'invoiceValidationStatus')
            expect(status?.getAttribute('data-verdict')).toBe('valid')
            expect(status?.textContent).toBe('Valid: no errors or warnings.')
            expect(
                texts(
                    byTag(
                        byPart(section, 'invoiceValidationDetails')[0]!,
                        'LI',
                    ),
                ),
            ).toEqual([
                'Profile: EN 16931',
                'Syntax: Cross Industry Invoice (CII)',
                'Rules: EN 16931',
            ])
            expect(texts(byTag(section, 'H4'))).toEqual(['Not checked'])
            expect(
                texts(byTag(byPart(section, 'invoiceUnchecked')[0]!, 'LI')),
            ).toEqual([
                'Elements that EN 16931 does not use get no warnings (UBL-CR and the warnings of CII-SR).',
            ])
            expect(byTag(section, 'DETAILS')).toEqual([])
        },
    )
})

clientTest('lists the errors first and the warnings closed', async () => {
    await withValidationView(
        invalidXml(),
        { validation: await ready(invalidXml()) },
        async (section) => {
            const [status] = byPart(section, 'invoiceValidationStatus')
            expect(status?.getAttribute('data-verdict')).toBe('invalid')
            expect(status?.textContent).toBe('Invalid: 3 errors, 1 warning.')
            expect(
                texts(
                    byTag(
                        byPart(section, 'invoiceValidationDetails')[0]!,
                        'LI',
                    ),
                ),
            ).toContain('Rules: EN 16931 and XRechnung 3.0.2')
            const groups = byTag(section, 'DETAILS')
            expect(
                groups.map((group) => [
                    byTag(group, 'SUMMARY')[0]?.textContent,
                    group.getAttribute('open'),
                    byTag(group, 'UL')[0]?.getAttribute('aria-label'),
                ]),
            ).toEqual([
                ['Errors (3)', '', 'Errors (3)'],
                ['Warnings (1)', undefined, 'Warnings (1)'],
            ])
            const errors = byPart(groups[0]!, 'invoiceFinding')
            expect(
                errors.map((item) => item.getAttribute('data-severity')),
            ).toEqual(['error', 'error', 'error'])
            expect(texts(byPart(groups[0]!, 'invoiceFindingRule'))).toEqual([
                'UBL-SR-46',
                'UBL-SR-47',
                'BR-CO-03',
            ])
            const [rule, message, position, buttons] = errors[2]!.children
            expect(rule?.textContent).toBe('BR-CO-03 · BT-7, BT-8')
            expect(message?.textContent).toMatch(/\S/)
            expect(position?.getAttribute('data-pdf-part')).toBe(
                'invoiceFindingPosition',
            )
            // BR-CO-03 points to the credit note, which has both a VAT
            // point date and its code.
            expect(position?.textContent).toBe(
                'Line 3, column 1 /CreditNote[1]',
            )
            expect(byTag(position!, 'CODE')).toHaveLength(1)
            // The syntax rules name no business terms and no sections.
            expect(errors[0]!.children.map(({ tagName }) => tagName)).toEqual([
                'P',
                'P',
                'P',
            ])
            expect(texts(byTag(buttons!, 'BUTTON'))).toEqual(['Document'])
            const warning = byPart(groups[1]!, 'invoiceFinding')[0]!
            expect(warning.getAttribute('data-severity')).toBe('warning')
            expect(warning.children[0]?.textContent).toBe('BR-51 · BT-87')
        },
    )
})

clientTest('goes from a finding to the section with its data', async () => {
    await withValidationView(
        invalidXml(),
        { validation: await ready(invalidXml()) },
        async (section, { view }) => {
            const document = byTag(view, 'H3').find(
                ({ textContent }) => textContent === 'Document',
            )!
            expect(document.getAttribute('tabindex')).toBe('-1')
            const [button] = screenOf(section).all('BR-CO-03 in Document')
            expect(button?.textContent).toBe('Document')
            expect(button?.getAttribute('type')).toBe('button')
            await fire(button!, 'click')
            expect(document.ownerDocument.activeElement).toBe(document)
            const payment = byTag(view, 'H3').find(
                ({ textContent }) => textContent === 'Payment',
            )!
            await fire(screenOf(section).get('BR-51 in Payment'), 'click')
            expect(payment.ownerDocument.activeElement).toBe(payment)
        },
    )
})

clientTest('opens the warnings of a valid invoice', async () => {
    await withValidationView(
        warningXml(),
        { validation: await ready(warningXml()) },
        async (section) => {
            expect(
                byPart(section, 'invoiceValidationStatus')[0]?.textContent,
            ).toBe('Valid with 1 warning.')
            const [group] = byTag(section, 'DETAILS')
            expect(group?.getAttribute('open')).toBe('')
            expect(byTag(group!, 'SUMMARY')[0]?.textContent).toBe(
                'Warnings (1)',
            )
            expect(
                screenOf(section).all('BR-CL-21 in Line items'),
            ).toHaveLength(1)
        },
    )
})

clientTest('says which profiles and parts it does not check', async () => {
    await withValidationView(
        minimumXml(),
        { validation: await ready(minimumXml()) },
        async (section) => {
            const [status] = byPart(section, 'invoiceValidationStatus')
            expect(status?.getAttribute('data-verdict')).toBe('not-validatable')
            expect(status?.textContent).toBe(
                'Not validatable. The profile MINIMUM does not conform to EN 16931, so its rules do not apply.',
            )
            expect(
                texts(
                    byTag(
                        byPart(section, 'invoiceValidationDetails')[0]!,
                        'LI',
                    ),
                ),
            ).toEqual([
                'Profile: MINIMUM',
                'Syntax: Cross Industry Invoice (CII)',
            ])
            expect(byTag(section, 'H4')).toEqual([])
            expect(byTag(section, 'DETAILS')).toEqual([])
        },
    )
    await withValidationView(
        extendedXml(),
        { validation: await ready(extendedXml()) },
        async (section) => {
            expect(
                texts(byTag(byPart(section, 'invoiceUnchecked')[0]!, 'LI')),
            ).toEqual([
                'The structure was checked against the full CII schema, not against the narrower schema of the Factur-X profile.',
                'Data of the EXTENDED profile beyond EN 16931 was checked against the CII schema only, not against the rules of the EXTENDED profile.',
                'Elements that EN 16931 does not use get no warnings (UBL-CR and the warnings of CII-SR).',
            ])
        },
    )
})

clientTest('says when the validation failed or dropped findings', async () => {
    const finding: XmlInvoiceFinding = {
        rule: 'BR-CO-10',
        severity: 'error',
        fields: ['BT-106'],
        message: 'The sum of the line net amounts is wrong.',
        line: 4,
        column: 2,
        path: '/Invoice[1]/cac:LegalMonetaryTotal[1]',
    }
    const truncated: XmlInvoiceValidation = {
        status: 'invalid',
        syntax: 'ubl-invoice',
        profile: 'EN 16931',
        specificationId: 'urn:cen.eu:en16931:2017',
        rules: 'EN 16931',
        findings: Array.from({ length: 1000 }, () => finding),
        unchecked: [],
        truncated: true,
    }
    await withValidationView(
        validXml(),
        { validation: { status: 'failed' } },
        async (section, { update, view }) => {
            expect(
                byPart(section, 'invoiceValidationStatus')[0]?.textContent,
            ).toBe('Could not validate the invoice.')
            await update({ validation: readyWith(truncated) })
            const shown = sectionOf(view)!
            expect(texts(byPart(shown, 'invoiceNote'))).toContain(
                'The validation found more than the 1,000 findings listed here.',
            )
            expect(
                byPart(shown, 'invoiceValidationStatus')[0]?.textContent,
            ).toBe('Invalid: 1,000 errors.')
            expect(byPart(shown, 'invoiceFinding')).toHaveLength(1000)
            expect(screenOf(shown).all('BR-CO-10 in Totals')).toHaveLength(1000)
        },
    )
})

clientTest('marks what stays English in a German view', async () => {
    const xml = invalidXml()
    const validation = await ready(xml)
    const { locale: _locale, ...germanTexts } = viewerGerman
    const { uncheckedParts: _parts, ...withoutParts } = viewerGerman
    for (const [language, finding, unchecked] of [
        [undefined, undefined, undefined],
        [viewerGerman, 'en', undefined],
        // Without a locale, nothing says that the view is not English.
        [germanTexts, undefined, undefined],
        [withoutParts, 'en', 'en'],
    ] as const)
        // eslint-disable-next-line no-await-in-loop -- One view after another.
        await withValidationView(
            xml,
            { validation, language },
            async (_, { view }) => {
                const [first] = byPart(view, 'invoiceFinding')
                const [, message] = first!.children
                expect(message?.getAttribute('lang')).toBe(finding)
                expect(message?.textContent).toMatch(/\S/)
                const [list] = byPart(view, 'invoiceUnchecked')
                expect(byTag(list!, 'LI')[0]?.getAttribute('lang')).toBe(
                    unchecked,
                )
            },
        )
})

/** The button that saves the report, if the section has one. */
function reportButton(section: HostElement) {
    return byTag(section, 'BUTTON').find(
        ({ textContent }) => textContent === 'Download report',
    )
}

clientTest('saves the report of its result as JSON', async () => {
    const xml = invalidXml()
    const validation = await ready(xml)
    await withPageDocument(async ({ downloads }) => {
        await withValidationView(
            xml,
            { validation },
            async (section, { errors }) => {
                const button = reportButton(section)!
                expect(button.getAttribute('type')).toBe('button')
                expect(button.getAttribute('data-pdf-part')).toBe(
                    'button downloadInvoiceReportButton',
                )
                await fire(button, 'click')
                await screenOf(section).until(() => downloads.length === 1)
                expect(downloads[0]!.name).toBe('RE-2026-0042-validation.json')
                const text = new TextDecoder().decode(await downloads[0]!.file)
                // The same report as the function, with the name of the XML.
                const report = await createXmlInvoiceReport(
                    validation.status === 'ready'
                        ? validation.result
                        : { status: 'unsupported' },
                    xml,
                    { fileName: 'invoice.xml' },
                )
                expect(text).toBe(`${JSON.stringify(report, null, 2)}\n`)
                expect(JSON.parse(text)).toMatchObject({
                    status: 'invalid',
                    errors: 3,
                    warnings: 1,
                })
                expect(errors).toEqual([])
            },
        )
    })
})

clientTest(
    'offers a report only for a result, and reports a failed save',
    async () => {
        const xml = validXml()
        await withPageDocument(async ({ downloads, refuse }) => {
            await withValidationView(
                xml,
                { validation: { status: 'validating' } },
                async (section, { errors, update, view }) => {
                    expect(reportButton(section)).toBeUndefined()
                    await update({ validation: { status: 'failed' } })
                    expect(reportButton(sectionOf(view)!)).toBeUndefined()
                    // A result that names no invoice can be saved too.
                    await update({
                        validation: readyWith({ status: 'unsupported' }),
                    })
                    const refused = new Error('No more elements')
                    refuse(refused)
                    await fire(reportButton(sectionOf(view)!)!, 'click')
                    await screenOf(view).until(() => errors.length === 1)
                    expect(errors).toEqual([refused])
                    expect(downloads).toEqual([])
                },
            )
        })
    },
)

clientTest('brings its styles with the nonce unless unstyled', async () => {
    const validation = await ready(invalidXml())
    await withValidationView(
        invalidXml(),
        { validation, nonce: 'n0nce' },
        async (section, { update, view }) => {
            const [style] = byTag(section, 'STYLE')
            expect(style?.getAttribute('nonce')).toBe('n0nce')
            expect(style?.textContent).toContain(
                '[data-pdf-part~="invoiceFinding"]',
            )
            expect(style?.textContent).toStartWith('@layer base{')
            await update({ validation, unstyled: true })
            expect(byTag(view, 'STYLE')).toEqual([])
            // The parts stay for apps that style the viewer themselves.
            expect(byPart(view, 'invoiceFindingGroup')).toHaveLength(2)
        },
    )
})
