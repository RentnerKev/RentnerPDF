/** @jsxImportSource react */
// The viewer with real files: the bundled worker opens and paints them.
import { expect, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import * as React from 'react'
import { document, image, page, text } from '../../../../index.ts'
import PdfViewer, {
    type PdfViewerProps,
    type PdfViewerProgress,
} from '../../../../viewer.ts'
import { fixture, notoSans } from '../../../fixtures.ts'
import {
    enter,
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'
import { withPageDocument } from '../../page-document.ts'

// React exposes act() in its development build.
const isSkipped = process.env.NODE_ENV === 'production'
// Debug builds of the engine take some seconds to compile in each worker.
function clientTest(name: string, run: () => Promise<void>) {
    return test.skipIf(isSkipped)(name, run, 60_000)
}

const letterhead = fixture('pdf/letterhead.pdf')
const form = fixture('pdf/viewer-form.pdf')

function layout(...lines: string[]) {
    return {
        document: document(
            { title: 'Layout' },
            lines.map((line) => page({ size: 'A5' }, [text(line)])),
        ),
        fonts: [notoSans],
        defaultFont: false as const,
    }
}

interface Viewer extends ReturnType<typeof screenOf> {
    readonly container: HostElement
    readonly errors: readonly unknown[]
    readonly update: (props: Partial<PdfViewerProps>) => Promise<void>
}

async function withViewer(
    props: PdfViewerProps,
    run: (viewer: Viewer) => Promise<void>,
): Promise<void> {
    const errors: unknown[] = []
    await withReactRoot(async (root, container) => {
        let current = props
        async function update(changes: Partial<PdfViewerProps>) {
            current = { ...current, ...changes }
            await React.act(async () =>
                root.render(
                    <PdfViewer
                        onError={(error) => void errors.push(error)}
                        {...current}
                    />,
                ),
            )
        }
        await update({})
        await run({ ...screenOf(container), container, errors, update })
    })
}

function isPainted({ all }: Viewer) {
    return all('Page 1')[0]?.getAttribute('aria-hidden') === 'false'
}
function byText(root: HostElement, content: string) {
    return root
        .findAll(({ tagName }) => tagName === 'BUTTON')
        .find(({ textContent }) => textContent === content)!
}

/** The fields for several lines; the form of the fixture has one. */
function notes(root: HostElement) {
    return root.findAll(({ tagName }) => tagName === 'TEXTAREA')
}

clientTest('opens a file and shows another one in its place', async () => {
    const progress: PdfViewerProgress[] = []
    function onProgress(step: PdfViewerProgress) {
        progress.push(step)
    }
    await withViewer(
        { source: new Blob([new Uint8Array(letterhead)]), onProgress },
        async (viewer) => {
            const { container, get, errors, update, until } = viewer
            // A fast worker is ready before React returns, so the status of
            // an opening file has its test in ViewerShell.test.tsx.
            await until(() => isPainted(viewer))
            expect(get('Page 1').frames).toEqual([{ width: 596, height: 842 }])
            expect(progress.at(-1)).toEqual({
                loaded: letterhead.length,
                total: letterhead.length,
            })

            await update({ source: new Uint8Array(form) })
            await until(() => notes(container).length > 0)
            await until(() => isPainted(viewer))
            expect(errors).toEqual([])
        },
    )
})

clientTest('says that a file is broken and opens the next one', async () => {
    const broken = new TextEncoder().encode('This is a letter, not a PDF.')
    await withViewer({ source: broken }, async (viewer) => {
        const { container, errors, update, until } = viewer
        await until(() => errors.length > 0)
        expect(errors).toMatchObject([{ code: 'INVALID_DOCUMENT' }])
        expect(container.textContent).toContain('Could not open the PDF.')
        await update({ source: letterhead })
        await until(() => isPainted(viewer))
        expect(errors).toHaveLength(1)
    })
})

/** A small XRechnung in UBL syntax. */
const ublInvoice = `<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
<cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</cbc:CustomizationID>
<cbc:ID>RE-2026-0100</cbc:ID>
<cbc:IssueDate>2026-12-20</cbc:IssueDate>
<cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>
<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
<cac:AccountingSupplierParty><cac:Party><cac:PartyLegalEntity><cbc:RegistrationName>Example Seller GmbH</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingSupplierParty>
<cac:AccountingCustomerParty><cac:Party><cac:PartyLegalEntity><cbc:RegistrationName>Example Buyer AG</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingCustomerParty>
<cac:LegalMonetaryTotal><cbc:PayableAmount currencyID="EUR">119.00</cbc:PayableAmount></cac:LegalMonetaryTotal>
</Invoice>`

/** Counts the viewer workers that start while `run` runs. */
async function countingWorkers(
    run: (workers: () => number) => Promise<void>,
): Promise<void> {
    const { Worker } = globalThis
    let workers = 0
    globalThis.Worker = new Proxy(Worker, {
        construct(target, args: ConstructorParameters<typeof Worker>) {
            workers++
            return Reflect.construct(target, args)
        },
    })
    try {
        await run(() => workers)
    } finally {
        globalThis.Worker = Worker
    }
}

/** The values of the first list of the invoice: its document data. */
function documentFields(root: HostElement) {
    return Object.fromEntries(
        root
            .findAll(({ tagName }) => tagName === 'DL')[0]!
            .children.map((row) =>
                row.children.map(({ textContent }) => textContent),
            ),
    )
}

clientTest(
    'shows invoice XML in place of pages without the PDF engine',
    async () => {
        const cii = fixture('zugferd/factur-x.xml')
        const sources = [
            // Neither the name nor the type of a file decides.
            [
                new File([new Uint8Array(cii)], 'source.pdf', {
                    type: 'application/pdf',
                }),
                {
                    'Invoice number': 'RE-2026-0042',
                    'Document type': 'Invoice (380)',
                    Syntax: 'Cross Industry Invoice (CII)',
                },
            ],
            [
                new Uint8Array(
                    fixture('e-invoices/all-fields-credit-note.cii.xml'),
                ),
                {
                    'Invoice number': 'CN-2026-0099',
                    'Document type': 'Credit note (381)',
                    Syntax: 'Cross Industry Invoice (CII)',
                },
            ],
            [
                new Blob([
                    fixture('e-invoices/all-fields-credit-note.ubl.xml'),
                ]),
                {
                    'Document type': 'Credit note (381)',
                    Syntax: 'UBL credit note',
                },
            ],
            [
                new TextEncoder().encode(ublInvoice).buffer,
                {
                    'Invoice number': 'RE-2026-0100',
                    'Document type': 'Invoice (380)',
                    Syntax: 'UBL invoice',
                },
            ],
        ] as const
        await countingWorkers(async (workers) => {
            for (const [source, fields] of sources)
                // eslint-disable-next-line no-await-in-loop -- One viewer after another.
                await withViewer(
                    { source },
                    async ({ all, get, until, errors }) => {
                        // The viewer reads the first bytes before it knows.
                        await until(() => all('Invoice data').length > 0)
                        const panel = get('Invoice data')
                        await until(() =>
                            panel.textContent.includes('Document'),
                        )
                        expect(documentFields(panel)).toMatchObject(fields)
                        expect(get('PDF pages').getAttribute('hidden')).toBe('')
                        expect(all('Toggle sidebar')).toEqual([])
                        expect(all('Zoom in')).toEqual([])
                        expect(errors).toEqual([])
                    },
                )
            expect(workers()).toBe(0)
        })
    },
)

clientTest('says what an XML file is and opens the next PDF', async () => {
    const cases = [
        [
            '<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg"/>',
            'This XML file contains no invoice that the viewer can show.',
        ],
        [
            ublInvoice.replace('</cac:LegalMonetaryTotal>', ''),
            'This XML file is damaged.',
        ],
    ] as const
    await countingWorkers(async (workers) => {
        for (const [xml, message] of cases)
            // eslint-disable-next-line no-await-in-loop -- One viewer after another.
            await withViewer(
                { source: new TextEncoder().encode(xml) },
                async ({ all, until, errors }) => {
                    await until(
                        () => all('Invoice data')[0]?.textContent === message,
                    )
                    expect(errors).toEqual([])
                },
            )
        expect(workers()).toBe(0)
        await withViewer(
            { source: new TextEncoder().encode(ublInvoice) },
            async (viewer) => {
                const { all, get, update, until } = viewer
                await until(() => all('Invoice data').length > 0)
                await update({ source: letterhead })
                await until(() => isPainted(viewer))
                expect(all('Invoice data')).toEqual([])
                expect(get('PDF pages').getAttribute('hidden')).toBeUndefined()
                expect(workers()).toBe(1)
            },
        )
    })
})

clientTest('asks for the password until it is right', async () => {
    const pdf = await PDF.load(letterhead)
    pdf.setProtection({ userPassword: 'geheim' })
    await withViewer({ source: await pdf.save() }, async (viewer) => {
        const { container, all, get, errors, until } = viewer
        function isAsking() {
            return all('Password-protected PDF').length > 0
        }
        async function answer(password: string) {
            const [input] = get('Password-protected PDF').findAll(
                ({ tagName }) => tagName === 'INPUT',
            )
            input!.enter(password)
            await fire(byText(container, 'Unlock PDF'), 'click')
        }
        await until(isAsking)
        expect(container.textContent).not.toContain('Incorrect password')
        await answer('falsch')
        await until(isAsking)
        expect(container.textContent).toContain('Incorrect password')
        await answer('geheim')
        await until(() => isPainted(viewer))
        expect(errors).toEqual([])
    })
})

clientTest('asks for no password if only the owner has one', async () => {
    const pdf = await PDF.load(letterhead)
    pdf.setProtection({ ownerPassword: 'chefin' })
    await withViewer({ source: await pdf.save() }, async (viewer) => {
        const { all, errors, until } = viewer
        let hasAsked = false
        await until(() => {
            hasAsked ||= all('Password-protected PDF').length > 0
            return hasAsked || isPainted(viewer)
        })
        expect(hasAsked).toBe(false)
        expect(errors).toEqual([])
    })
})

clientTest('a viewer that goes away stops opening its file', async () => {
    const progress: PdfViewerProgress[] = []
    const errors: unknown[] = []
    await withReactRoot(async (root) => {
        await React.act(async () =>
            root.render(
                <PdfViewer
                    source={letterhead}
                    onProgress={(step) => void progress.push(step)}
                    onError={(error) => void errors.push(error)}
                />,
            ),
        )
        await React.act(async () => root.render(null))
        const { length } = progress
        await Bun.sleep(100)
        expect(progress).toHaveLength(length)
        expect(errors).toEqual([])
    })
})

clientTest('keeps a layout on the screen until the next is ready', async () => {
    await withViewer({ source: layout('One', 'Two') }, async (viewer) => {
        const { container, get, all, errors, update, until } = viewer
        await until(() => isPainted(viewer))
        const canvas = get('Page 1')
        await until(() => container.textContent.includes('One'))
        expect(get('Page navigation').textContent).toContain('of 2')

        // The same document again is no new layout.
        const { length } = canvas.frames
        await update({ source: layout('One', 'Two') })
        await Bun.sleep(50)
        expect(canvas.frames).toHaveLength(length)

        await update({ source: layout('First') })
        await update({ source: layout('Second') })
        expect(all('Page 1')).toEqual([canvas])
        await until(() => container.textContent.includes('Second'))
        expect(get('Page navigation').textContent).toContain('of 1')
        expect(canvas.frames.length).toBeGreaterThan(length)

        // A layout that fails leaves the last one.
        const broken = document({ title: 'Broken' }, [
            page({}, [image({ src: new Uint8Array(4) })]),
        ])
        await update({ source: { document: broken } })
        await until(() => errors.length > 0)
        expect(container.textContent).toContain('Second')
        expect(container.textContent).not.toContain('Could not open')
    })
})

clientTest('a first layout that fails says so', async () => {
    const source = {
        document: document({ title: 'Broken' }, [
            page({}, [image({ src: new Uint8Array(4) })]),
        ]),
    }
    await withViewer({ source }, async ({ container, errors, until }) => {
        await until(() => errors.length > 0)
        expect(container.textContent).toContain('Could not open the PDF.')
    })
})

clientTest('downloads the file with the values of its form', async () => {
    await withViewer({ source: form, fileName: 'Offer' }, async (viewer) => {
        const { container, get, errors, until } = viewer
        await until(() => isPainted(viewer))
        await until(() => notes(container).length > 0)
        await enter(notes(container)[0]!, 'Filled in')
        await withPageDocument(async ({ downloads }) => {
            await fire(get('Download PDF'), 'click')
            await until(() => downloads.length > 0)
            expect(downloads).toMatchObject([{ name: 'Offer.pdf' }])
            const saved = await PDF.load(await downloads[0]!.file)
            const values = saved
                .getForm()!
                .getFields()
                .map((item) => item.getValue())
            expect(values).toContain('Filled in')
        })
        expect(errors).toEqual([])
    })
})

clientTest('downloads form text in the script of a passed font', async () => {
    const arabic = fixture('fonts/NotoNaskhArabic-Regular.ttf')
    await withViewer({ source: form }, async (viewer) => {
        const { container, get, errors, update, until } = viewer
        await until(() => isPainted(viewer))
        await until(() => notes(container).length > 0)
        await enter(notes(container)[0]!, 'مرحبا')
        await withPageDocument(async ({ downloads }) => {
            await fire(get('Download PDF'), 'click')
            await until(() => errors.length > 0)
            expect(errors).toMatchObject([{ code: 'INCOMPLETE_RENDER' }])

            await update({ formFonts: [arabic] })
            await fire(get('Download PDF'), 'click')
            await until(() => downloads.length > 0)
            const saved = await PDF.load(await downloads[0]!.file)
            const [field] = saved.getForm()!.getFields()
            expect(field?.getValue()).toBe('مرحبا')
        })
        expect(errors).toHaveLength(1)
    })
})

clientTest('prints the whole file from a hidden frame', async () => {
    await withViewer({ source: letterhead }, async (viewer) => {
        const { get, errors, until } = viewer
        await until(() => isPainted(viewer))
        await withPageDocument(async ({ frames }) => {
            await fire(get('Print PDF'), 'click')
            await until(() => frames.length > 0)
            const [frame] = frames
            expect(await frame!.file).toEqual(letterhead)
            frame!.dispatchEvent(new Event('load'))
            expect(frame!.contentWindow?.printed).toBe(1)
            expect(frame!.isConnected).toBe(true)
            frame!.contentWindow?.dispatchEvent(new Event('afterprint'))
            expect(frame!.isConnected).toBe(false)
        })
        expect(errors).toEqual([])
    })
})
