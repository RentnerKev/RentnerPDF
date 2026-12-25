/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import { InvoiceView } from '../../../../react/Components/InvoiceView/InvoiceView.tsx'
import type { PdfViewerLanguage } from '../../../../react/Components/PdfViewer/Types/viewer-language.types.ts'
import { viewerGerman } from '../../../../react/Components/PdfViewer/viewer-german.ts'
import { viewerParts } from '../../../../react/Components/PdfViewer/viewer-styles.ts'
import { fixture } from '../../../fixtures.ts'
import {
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'
import { withPageDocument } from '../../page-document.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

/** The credit note, with other content of its attachment `timesheet.pdf`. */
function creditNote(syntax: 'cii' | 'ubl', content = 'JVBERi0xLjcK') {
    return new TextDecoder()
        .decode(fixture(`e-invoices/all-fields-credit-note.${syntax}.xml`))
        .replace('JVBERi0xLjcK', content)
}

function byPart(element: HostElement, part: string) {
    return element.findAll((child) =>
        (child.getAttribute('data-pdf-part') ?? '').split(' ').includes(part),
    )
}
function downloadButtons(view: HostElement) {
    return byPart(view, 'downloadInvoiceAttachmentButton')
}
function alerts(view: HostElement) {
    return view
        .findAll((element) => element.getAttribute('role') === 'alert')
        .map(({ textContent }) => textContent)
}

/** Shows an invoice; `show` replaces it in place. */
async function withInvoice(
    xml: string,
    run: (
        view: HostElement,
        tools: {
            readonly errors: readonly unknown[]
            readonly show: (xml: string) => Promise<void>
        },
    ) => Promise<void>,
    language?: PdfViewerLanguage,
): Promise<void> {
    const errors: unknown[] = []
    function onError(error: unknown) {
        errors.push(error)
    }
    await withReactRoot(async (root, container) => {
        async function show(next: string) {
            const reading = await readXmlInvoice(next)
            if (reading.status !== 'ready')
                throw new Error(JSON.stringify(reading))
            await React.act(async () =>
                root.render(
                    <InvoiceView
                        part={viewerParts({}, undefined, undefined, language)}
                        invoice={reading.invoice}
                        onError={onError}
                    />,
                ),
            )
        }
        await show(xml)
        await run(container, { errors, show })
    })
}

for (const syntax of ['cii', 'ubl'] as const)
    clientTest(`saves a file embedded in ${syntax} on a click`, async () => {
        const bytes = Uint8Array.from({ length: 300 }, (_, index) => index)
        const content = Buffer.from(bytes)
            .toString('base64')
            .replace(/.{76}/g, '$&\n')
        await withPageDocument(async ({ downloads }) => {
            await withInvoice(
                creditNote(syntax, content),
                async (view, { errors }) => {
                    await screenOf(view).until(
                        () => downloadButtons(view).length === 1,
                    )
                    const [button] = downloadButtons(view)
                    expect(button?.tagName).toBe('BUTTON')
                    expect(button?.getAttribute('type')).toBe('button')
                    expect(button?.getAttribute('data-pdf-part')).toBe(
                        'button downloadInvoiceAttachmentButton',
                    )
                    expect(button?.textContent).toBe('Download timesheet.pdf')
                    // Below the reference, the address and the type.
                    const row = button!.parentNode!.parentNode!
                    expect(
                        row.children.map(({ textContent }) => textContent),
                    ).toEqual([
                        'Supporting document',
                        'SUP-1: Timesheet',
                        'https://example.com/timesheet.pdf',
                        'timesheet.pdf, application/pdf',
                        'Download timesheet.pdf',
                    ])
                    // The address stays a text.
                    expect(
                        view.findAll(({ tagName }) => tagName === 'A'),
                    ).toEqual([])
                    expect(downloads).toEqual([])

                    await fire(button!, 'click')
                    expect(downloads.map(({ name }) => name)).toEqual([
                        'timesheet.pdf',
                    ])
                    expect(await downloads[0]!.file).toEqual(bytes)
                    expect(alerts(view)).toEqual([])
                    expect(errors).toEqual([])
                },
            )
        })
    })

clientTest('says that a file is damaged and reports it', async () => {
    await withPageDocument(async ({ downloads }) => {
        await withInvoice(
            creditNote('cii', 'JVBERi0xLj?'),
            async (view, { errors, show }) => {
                await screenOf(view).until(
                    () => downloadButtons(view).length === 1,
                )
                // Nothing decodes the file before the click.
                expect(alerts(view)).toEqual([])
                expect(errors).toEqual([])
                await fire(downloadButtons(view)[0]!, 'click')
                expect(downloads).toEqual([])
                expect(alerts(view)).toEqual([
                    'Could not save this file: its content is damaged.',
                ])
                expect(errors).toEqual([
                    new Error(
                        'A file embedded in the invoice is not valid Base64',
                    ),
                ])

                // The message does not stay for the file of another invoice.
                await show(creditNote('cii'))
                expect(alerts(view)).toEqual([])
                await fire(downloadButtons(view)[0]!, 'click')
                expect(downloads).toHaveLength(1)
                expect(errors).toHaveLength(1)
            },
        )
    })
})

clientTest('reports a browser that takes no download', async () => {
    await withPageDocument(async ({ downloads, refuse }) => {
        await withInvoice(creditNote('ubl'), async (view, { errors }) => {
            await screenOf(view).until(() => downloadButtons(view).length === 1)
            const refused = new Error('No more elements')
            refuse(refused)
            await fire(downloadButtons(view)[0]!, 'click')
            expect(errors).toEqual([refused])
            // The file itself is fine.
            expect(alerts(view)).toEqual([])
            expect(downloads).toEqual([])
        })
    })
})

clientTest('shows the name that it saves, from left to right', async () => {
    const xml = creditNote('ubl')
        .replace('filename="timesheet.pdf"', 'filename="../a&#x202E;fdp.exe"')
        .replace('mimeCode="application/pdf"', 'mimeCode="text/html"')
    await withPageDocument(async ({ downloads }) => {
        await withInvoice(xml, async (view) => {
            await screenOf(view).until(() => downloadButtons(view).length === 1)
            const [button] = downloadButtons(view)
            expect(button?.textContent).toBe('Download _afdp.exe')
            const [name] = button!.findAll(({ tagName }) => tagName === 'BDI')
            expect(name?.getAttribute('dir')).toBe('ltr')
            await fire(button!, 'click')
            expect(downloads[0]?.name).toBe('_afdp.exe')
        })
    })
})

clientTest('names a file without a name in the language', async () => {
    const xml = creditNote('ubl').replace(
        'filename="timesheet.pdf"',
        'filename="..."',
    )
    await withPageDocument(async ({ downloads }) => {
        for (const [language, label, saved] of [
            [undefined, 'Download attachment.pdf', 'attachment.pdf'],
            [viewerGerman, 'Anhang.pdf herunterladen', 'Anhang.pdf'],
        ] as const)
            // eslint-disable-next-line no-await-in-loop -- One view after another.
            await withInvoice(
                xml,
                async (view) => {
                    await screenOf(view).until(
                        () => downloadButtons(view).length === 1,
                    )
                    const [button] = downloadButtons(view)
                    expect(button?.textContent).toBe(label)
                    await fire(button!, 'click')
                    expect(downloads.at(-1)?.name).toBe(saved)
                },
                language,
            )
    })
})

clientTest('offers nothing for a document without a file', async () => {
    const empty = creditNote('cii', ' ')
    const linked = creditNote('cii').replace(
        /<ram:AttachmentBinaryObject.*<\/ram:AttachmentBinaryObject>/,
        '',
    )
    for (const xml of [empty, linked])
        // eslint-disable-next-line no-await-in-loop -- One view after another.
        await withInvoice(xml, async (view) => {
            expect(view.textContent).toContain(
                'https://example.com/timesheet.pdf',
            )
            // As long as the code of the button would take to arrive.
            await import('../../../../react/Components/InvoiceView/Components/InvoiceAttachment.tsx')
            expect(downloadButtons(view)).toEqual([])
        })
})
