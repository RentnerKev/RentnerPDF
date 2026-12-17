/** @jsxImportSource react */
// The viewer with real files: the bundled worker opens and paints them.
import { expect, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import * as React from 'react'
import { document, image, page, text } from '../../index.ts'
import PdfViewer, {
    type PdfViewerProps,
    type PdfViewerProgress,
} from '../../viewer.ts'
import { fixture, notoSans } from '../fixtures.ts'
import {
    enter,
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from './client-root.ts'
import { withPageDocument } from './page-document.ts'

// React exposes act() in its development build.
const isSkipped = process.env.NODE_ENV === 'production'
// Debug builds of the engine take some seconds to compile in each worker.
const clientTest = (name: string, run: () => Promise<void>) =>
    test.skipIf(isSkipped)(name, run, 60_000)

const letterhead = fixture('pdf/letterhead.pdf')
const form = fixture('pdf/viewer-form.pdf')

const layout = (...lines: string[]) => ({
    document: document(
        { title: 'Layout' },
        lines.map((line) => page({ size: 'A5' }, [text(line)])),
    ),
    fonts: [notoSans],
    defaultFont: false as const,
})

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
        const update: Viewer['update'] = async (changes) => {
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

const isPainted = ({ all }: Viewer) =>
    all('Page 1')[0]?.getAttribute('aria-hidden') === 'false'
const byText = (root: HostElement, content: string) =>
    root
        .findAll(({ tagName }) => tagName === 'BUTTON')
        .find(({ textContent }) => textContent === content)!

/** The fields for several lines; the form of the fixture has one. */
const notes = (root: HostElement) =>
    root.findAll(({ tagName }) => tagName === 'TEXTAREA')

clientTest('opens a file and shows another one in its place', async () => {
    const progress: PdfViewerProgress[] = []
    const onProgress = (step: PdfViewerProgress) => void progress.push(step)
    await withViewer(
        { source: new Blob([new Uint8Array(letterhead)]), onProgress },
        async (viewer) => {
            const { container, get, errors, update, until } = viewer
            // A fast worker is ready before React returns, so the status of
            // an opening file has its test in viewer-shell.test.tsx.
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

clientTest('asks for the password until it is right', async () => {
    const pdf = await PDF.load(letterhead)
    pdf.setProtection({ userPassword: 'geheim' })
    await withViewer({ source: await pdf.save() }, async (viewer) => {
        const { container, all, get, errors, until } = viewer
        const isAsking = () => all('Password-protected PDF').length > 0
        const answer = async (password: string) => {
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
