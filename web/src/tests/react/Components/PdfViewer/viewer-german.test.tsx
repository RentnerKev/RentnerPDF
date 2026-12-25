/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import { renderToStaticMarkup, renderToString } from 'react-dom/server'
import type { ViewerDocumentState } from '../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import { annotationTools } from '../../../../react/Components/PdfViewer/viewer-annotation-tools.ts'
import { ViewerExport } from '../../../../react/Components/PdfViewer/Components/ViewerExport.tsx'
import { ViewerInvoice } from '../../../../react/Components/PdfViewer/Components/ViewerInvoice.tsx'
import PdfViewer, {
    PdfViewerProvider,
    viewerGerman,
} from '../../../../viewer.ts'
import { fixture } from '../../../fixtures.ts'
import { enter, fire } from '../../client-root.ts'
import { germanPage, runsOf } from '../InvoiceView/invoice-pages.ts'
import { markedGerman, unmarkedTexts } from '../../marked-language.ts'
import {
    box,
    byTag,
    byText,
    emptyPage,
    fakeDocument,
    partOf,
    ready,
    tools,
    withViewer,
} from './viewer-screen.tsx'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

function marked(text: string) {
    return `⟦${text}⟧`
}
const allTools = {
    ...tools,
    annotations: annotationTools,
    Export: ViewerExport,
    Invoice: ViewerInvoice,
}
function rootOf(html: string) {
    return /<section[^>]*>/.exec(html)![0]
}

test('says nothing about its language by default', () => {
    const html = renderToStaticMarkup(<PdfViewer source="/invoice.pdf" />)
    expect(html).not.toContain('lang=')
    expect(rootOf(html)).toContain('aria-label="PDF viewer"')
    // A single text of the application makes it no other language.
    const own = renderToStaticMarkup(
        <PdfViewer
            source="/invoice.pdf"
            language={{ searchButton: 'Find in the invoice' }}
        />,
    )
    expect(own).toBe(html.replaceAll('Search PDF', 'Find in the invoice'))
})

test('is German with a matching lang from the first render', () => {
    const viewer = <PdfViewer source="/invoice.pdf" language={viewerGerman} />
    const html = renderToString(viewer)
    expect(renderToString(viewer)).toBe(html)
    expect(rootOf(html)).toContain('lang="de"')
    expect(rootOf(html)).toContain('aria-label="PDF-Anzeige"')
    expect(html).toContain('title="PDF durchsuchen"')
    expect(html).toContain('>Suchen</button>')
    expect(html).toContain('PDF wird geöffnet\u00a0…')
    const swiss = renderToString(
        <PdfViewer
            source="/invoice.pdf"
            language={{ ...viewerGerman, locale: 'de-CH' }}
        />,
    )
    expect(swiss).toBe(html.replace('lang="de"', 'lang="de-CH"'))
})

test('takes the language of the provider and replaces single texts', () => {
    const [inherited, changed, french, off] = renderToStaticMarkup(
        <PdfViewerProvider language={viewerGerman}>
            <PdfViewer source="/1.pdf" />
            <PdfViewerProvider language={{ searchButton: 'Volltextsuche' }}>
                <PdfViewer
                    source="/2.pdf"
                    language={{ printButton: 'Beleg drucken' }}
                />
            </PdfViewerProvider>
            <PdfViewer
                source="/3.pdf"
                language={{ locale: 'fr', searchButton: 'Rechercher' }}
            />
            <PdfViewer source="/4.pdf" language={{ locale: 'en' }} />
        </PdfViewerProvider>,
    )
        .split(/(?=<section)/)
        .filter((html) => html.startsWith('<section'))
    expect(inherited).toContain('title="PDF durchsuchen"')
    expect(inherited).toContain('title="PDF drucken"')
    expect(rootOf(changed!)).toContain('lang="de"')
    expect(changed).toContain('title="Volltextsuche"')
    expect(changed).toContain('title="Beleg drucken"')
    expect(changed).toContain('title="PDF herunterladen"')
    // Another language takes no German text for the ones it lacks.
    expect(rootOf(french!)).toContain('lang="fr"')
    expect(french).toContain('title="Rechercher"')
    expect(french).toContain('title="Print PDF"')
    expect(rootOf(off!)).toContain('lang="en"')
    expect(off).toContain('title="Search PDF"')
})

test('an invalid locale leaves the viewer without a lang', () => {
    for (const locale of ['', 'not a tag']) {
        const html = renderToStaticMarkup(
            <PdfViewer
                source="/invoice.pdf"
                language={{ ...viewerGerman, locale }}
            />,
        )
        expect(html).not.toContain('lang=')
        expect(html).toContain('title="PDF durchsuchen"')
    }
})

clientTest('has each text from the language while it opens', async () => {
    const states: readonly ViewerDocumentState[] = [
        { status: 'opening' },
        { status: 'opening', progress: { loaded: 1536 } },
        { status: 'opening', progress: { loaded: 1536, total: 2048 } },
        { status: 'password', incorrect: true, submit: () => {} },
        { status: 'failed' },
        ready(fakeDocument({ pageCount: 0 })),
    ]
    await withViewer(
        states[0]!,
        async ({ update, viewport }) => {
            const root = viewport.parentNode!.parentNode!
            const shown: string[] = []
            for (const document of states) {
                // eslint-disable-next-line no-await-in-loop -- One state after another.
                await update({ document })
                expect(unmarkedTexts(root)).toEqual(
                    // The size that has loaded.
                    viewport.textContent.includes('KiB') ? ['2 KiB'] : [],
                )
                shown.push(viewport.textContent)
            }
            expect(shown).toEqual([
                marked('PDF wird geöffnet\u00a0…'),
                `${marked('PDF wird geöffnet\u00a0…')}2 KiB`,
                `${marked('PDF wird geöffnet\u00a0…')}${marked('75\u00a0%')}`,
                expect.stringContaining(
                    marked('Das Passwort ist falsch. Bitte erneut versuchen.'),
                ),
                marked('Die PDF-Datei konnte nicht geöffnet werden.'),
                marked('Diese PDF-Datei enthält keine Seiten.'),
            ])
        },
        { language: markedGerman },
    )
})

clientTest('has each text from the language on an open PDF', async () => {
    await withViewer(
        ready(fakeDocument()),
        async ({ get, all, click, press, until, viewport, errors }) => {
            const root = viewport.parentNode!.parentNode!
            /** The titles of the outline are data of the PDF. */
            const outline = ['Terms', 'Notes']
            async function openTab(name: string) {
                return fire(
                    byText(
                        get(marked('Ansicht der Seitenleiste')),
                        marked(name),
                    ),
                    'click',
                )
            }
            expect(root.getAttribute('lang')).toBe('de')
            expect(get(marked('Seite 1')).frames).toHaveLength(1)
            expect(unmarkedTexts(root)).toEqual([])

            await openTab('Gliederung')
            await until(() => all(marked('PDF-Gliederung')).length === 1)
            expect(unmarkedTexts(root)).toEqual(outline)
            expect(all(marked('Terms aufklappen'))).toHaveLength(1)

            await press('f', { ctrlKey: true })
            const field = get(marked('Im Dokument suchen'))
            await enter(field, 'invoice')
            expect(unmarkedTexts(root)).toEqual(outline)
            await until(() => root.textContent.includes(marked('1 von 3')))
            await enter(field, 'receipt')
            await until(() =>
                root.textContent.includes(marked('Keine Treffer')),
            )
            expect(unmarkedTexts(root)).toEqual(outline)

            await openTab('Kommentare')
            expect(unmarkedTexts(root)).toEqual([])
            await click(marked('Ausgewählten Text markieren'))
            await until(() =>
                root.textContent.includes(
                    marked(
                        'Zuerst Text auf einer Seite auswählen oder danach suchen',
                    ),
                ),
            )
            await press('c')
            await until(() => all(marked('Kommentar auf Seite 1')).length === 1)
            expect(unmarkedTexts(root)).toEqual([])
            await click(marked('Kommentar auf Seite 1 entfernen'))
            expect(root.textContent).toContain(
                marked('Kommentar auf Seite 1 entfernt'),
            )

            await openTab('Export')
            expect(unmarkedTexts(root)).toEqual([])
            await click(marked('Seite 2'))
            await click(marked('Ausgewählte Seiten im Uhrzeigersinn drehen'))
            expect(all(marked('Seite 2, um 90° gedreht'))).toHaveLength(1)
            await click(marked('Ausgewählte Seiten nach oben verschieben'))
            expect(root.textContent).toContain(
                marked('Seite 2 steht jetzt an Stelle 1'),
            )
            expect(root.textContent).toContain(marked('1 Seite exportieren'))
            expect(unmarkedTexts(root)).toEqual([])

            const files = get(marked('Weitere PDFs'))
            Object.assign(files, { files: [new File(['%PDF-'], 'agb.pdf')] })
            await fire(files, 'change')
            await until(() => all(marked('agb.pdf entfernen')).length === 1)
            expect(root.textContent).toContain(marked('2 PDFs zusammenführen'))
            // The name of the file, and its tooltip.
            expect(unmarkedTexts(root)).toEqual(['agb.pdf', 'agb.pdf'])
            expect(errors).toEqual([])
        },
        { language: markedGerman, tools: allTools, sidebar: 'thumbnails' },
    )
})

/** The tools of the viewer, with a selection on these pages. */
function onPages(pages: readonly number[]) {
    return {
        ...allTools,
        annotations: {
            ...annotationTools,
            readMarks: async () =>
                pages.map((page) => ({
                    type: 'highlight' as const,
                    pageIndex: page - 1,
                    boxes: [box],
                    text: 'Invoice',
                })),
        },
    }
}

clientTest('says which pages a highlight is on', async () => {
    await withViewer(
        ready(fakeDocument()),
        async ({ press, until, update, viewport, errors }) => {
            const root = viewport.parentNode!.parentNode!
            for (const [pages, german, english] of [
                [
                    [2],
                    'Text auf Seite 2 markiert',
                    'Highlighted text on page 2',
                ],
                [
                    [1, 2],
                    'Text auf den Seiten 1 und 2 markiert',
                    'Highlighted text on page 1, 2',
                ],
                [
                    [1, 2, 3],
                    'Text auf den Seiten 1, 2 und 3 markiert',
                    'Highlighted text on page 1, 2, 3',
                ],
            ] as const) {
                /* eslint-disable no-await-in-loop -- One highlight after another. */
                await update({ language: viewerGerman, tools: onPages(pages) })
                await press('h')
                await until(() => root.textContent.includes(german))
                await update({ language: undefined })
                expect(root.textContent).toContain(english)
                /* eslint-enable no-await-in-loop */
            }
            expect(errors).toEqual([])
        },
        { tools: onPages([1]), sidebar: 'comments' },
    )
})

clientTest('changes the language of an open viewer', async () => {
    await withViewer(
        ready(fakeDocument()),
        async ({ all, get, click, press, until, update, viewport }) => {
            const root = viewport.parentNode!.parentNode!
            await press('c')
            await until(() => all('Comment on page 1').length === 1)
            await enter(get('Comment on page 1'), 'Who pays?')
            expect(root.textContent).toContain('Added a comment on page 1')

            await update({ language: viewerGerman })
            expect(root.getAttribute('lang')).toBe('de')
            // The work of the reader stays, and so does the last message.
            expect(get('Kommentar auf Seite 1').value).toBe('Who pays?')
            expect(root.textContent).toContain(
                'Kommentar auf Seite 1 hinzugefügt',
            )
            expect(all('Next page')).toEqual([])
            await click('Nächste Seite')
            expect(get('Seitenzahl').value).toBe('2')

            await update({ language: undefined })
            expect(root.getAttribute('lang')).toBeUndefined()
            expect(root.textContent).toContain('Added a comment on page 1')
            expect(get('Page number').value).toBe('2')
        },
        { tools: allTools },
    )
})

clientTest('shows the invoice of a PDF in German', async () => {
    const document = fakeDocument({
        getInvoiceFile: async () => ({
            name: 'factur-x.xml',
            xml: new Blob([new Uint8Array(fixture('zugferd/factur-x.xml'))]),
        }),
        getPageContent: async (index) => ({
            ...emptyPage,
            text: runsOf(index === 0 ? germanPage : []),
        }),
    })
    await withViewer(
        ready(document),
        async ({ until, viewport, errors }) => {
            const root = viewport.parentNode!.parentNode!
            const panel = partOf(root, 'invoicePanel')
            await until(
                () =>
                    panel.textContent.includes('15 übereinstimmend') &&
                    panel.textContent.includes(
                        'Gültig: keine Fehler oder Warnungen.',
                    ),
            )
            expect(
                byTag(panel, 'H3').map((title) => title.textContent),
            ).toEqual([
                'Vergleich mit den Seiten',
                'Prüfung',
                'Dokument',
                'Beteiligte',
                'Lieferung',
                'Referenzen',
                'Positionen (2)',
                'Umsatzsteueraufschlüsselung',
                'Gesamtsummen',
                'Zahlung',
            ])
            expect(panel.textContent).toContain('838,95\u00a0€')
            expect(panel.textContent).toContain('Deutschland (DE)')
            expect(errors).toEqual([])
        },
        { language: viewerGerman, tools: allTools, sidebar: 'invoice' },
    )
})
