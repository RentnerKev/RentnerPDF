import { expect, type Page, test } from '@playwright/test'
import { revisionColors } from '../src/viewer/markers.ts'
import { builtInPdfViewer } from './built-in-pdf-viewer.ts'

test.use(builtInPdfViewer)

type Mode = 'bytes' | 'document' | 'iframe'

/** Record readiness separately from the compositor, which may omit native PDFs. */
async function waitForRevision(
    page: Page,
    mode: Mode,
    revision: number,
    previousUrl = '',
) {
    const ready = await page.waitForFunction(
        ({ mode: previewMode, revision: expected, previousUrl: oldUrl }) => {
            const main = document.querySelector('main')
            if (main === null || Number(main.dataset.revision) !== expected)
                return

            let url = ''
            if (previewMode === 'iframe') {
                const frame = main.querySelector('iframe')
                if (
                    frame === null ||
                    frame.src === oldUrl ||
                    !frame.src.startsWith('blob:')
                )
                    return
                url = frame.src
            } else {
                const canvas = main.querySelector<HTMLCanvasElement>(
                    'canvas[aria-label="Page 1"]',
                )
                if (canvas === null || !window.hasRevision(canvas, expected))
                    return
            }

            return {
                url,
                readyAt: performance.now(),
                start: Number(main.dataset.startedAt),
            }
        },
        { mode, revision, previousUrl },
    )
    const result = await ready.jsonValue()
    await ready.dispose()
    if (result === undefined)
        throw new Error('Preview did not report readiness')
    return result
}

/** Detect the same colored PDF content in screenshots of either preview. */
async function samplePaint(page: Page, revision: number) {
    const screenshot = await page.screenshot()
    return await page.evaluate(
        async ({ png, color }) => {
            // Timestamp before decoding so decode time is excluded from this sample.
            const at = performance.now()
            const bytes = Uint8Array.from(atob(png), (character) =>
                character.charCodeAt(0),
            )
            const bitmap = await createImageBitmap(
                new Blob([bytes], { type: 'image/png' }),
            )
            try {
                const canvas = document.createElement('canvas')
                canvas.width = bitmap.width
                canvas.height = bitmap.height
                const context = canvas.getContext('2d')
                if (context === null)
                    throw new Error('Cannot read preview screenshot')
                context.drawImage(bitmap, 0, 0)
                const { data } = context.getImageData(
                    0,
                    0,
                    bitmap.width,
                    bitmap.height,
                )
                return { at, painted: window.containsInvoiceColor(data, color) }
            } finally {
                bitmap.close()
            }
        },
        { png: screenshot.toString('base64'), color: revisionColors[revision] },
    )
}

async function measure(
    page: Page,
    mode: Mode,
    revision: number,
    previousUrl: string,
) {
    const { url, readyAt, start } = await waitForRevision(
        page,
        mode,
        revision,
        previousUrl,
    )
    let sample = await samplePaint(page, revision)
    while (!sample.painted && sample.at - readyAt < 10_000) {
        // eslint-disable-next-line no-await-in-loop -- successive samples of the same paint
        sample = await samplePaint(page, revision)
    }
    const loadAt = await page.evaluate(() => {
        const value = document.querySelector('iframe')?.dataset.loadedAt
        return value === undefined ? undefined : Number(value)
    })

    return {
        url,
        timing: {
            readyMs: Math.round(readyAt - start),
            visibleSampleMs: sample.painted
                ? Math.round(sample.at - start)
                : null,
            iframeLoadEventMs:
                loadAt === undefined ? null : Math.round(loadAt - start),
        },
    }
}

for (const size of ['invoice', 'large']) {
    for (const mode of ['bytes', 'document', 'iframe'] as const) {
        test(`measures ${size} first load and updates in the ${mode} preview`, async ({
            page,
        }, testInfo) => {
            test.setTimeout(90_000)
            await page.goto(`/viewer.html?size=${size}&mode=${mode}`, {
                waitUntil: 'commit',
            })
            const first = await measure(page, mode, 0, '')
            const updates = []
            let url = first.url
            for (
                let revision = 1;
                revision < revisionColors.length;
                revision += 1
            ) {
                // eslint-disable-next-line no-await-in-loop -- each edit starts after the previous observation
                await page
                    .getByRole('button', { name: 'Revise invoice' })
                    .click()
                // eslint-disable-next-line no-await-in-loop -- each edit starts after the previous observation
                const update = await measure(page, mode, revision, url)
                url = update.url
                updates.push(update.timing)
            }
            const timing = {
                browser: testInfo.project.name,
                size: size === 'large' ? '1500 items' : '1 item',
                mode,
                readiness:
                    mode === 'iframe'
                        ? 'iframe blob URL attached'
                        : 'canvas pixels',
                first: first.timing,
                updates,
            }
            console.log(
                `PDF preview timing (ms, null = not observed) ${JSON.stringify(timing)}`,
            )
            expect(
                [first.timing, ...updates].every(
                    (sample) => sample.visibleSampleMs !== null,
                ),
            ).toBe(true)
        })
    }
}
