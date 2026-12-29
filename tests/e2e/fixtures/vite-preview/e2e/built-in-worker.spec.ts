import { expect, type Page, test } from '@playwright/test'
import { base, basePort, devPort, origin } from './servers.ts'
import { builtInPdfViewer } from './built-in-pdf-viewer.ts'
import { openChecks, runCheck } from './worker-helpers.ts'

// The worker that the package brings: `usePdf()`, `<PdfPreview>` and
// `createWorkerEngine()` without a worker file. The Vite plugin serves its
// script like the other engine files.

test.use(builtInPdfViewer)

const engineFile = /rentnerpdf_(?:worker|wasm)|NotoSans/

function status(page: Page) {
    return page.getByTestId('status')
}

/** The engine files that the page and its workers request. */
function engineRequests(page: Page): string[] {
    const files: string[] = []
    page.context().on('request', (request) => {
        const name = new URL(request.url()).pathname.split('/').at(-1) ?? ''
        if (engineFile.test(name)) files.push(name)
    })
    return files
}

for (const { name, url } of [
    { name: 'a build', url: '/built-in.html' },
    {
        name: 'a build with another base',
        url: `${origin(basePort)}${base}built-in.html`,
    },
    { name: 'vite dev', url: `${origin(devPort)}${base}built-in.html` },
])
    test(`${name} renders without a worker file or an engine`, async ({
        page,
    }) => {
        const requests = engineRequests(page)
        const workers: string[] = []
        page.on('worker', (worker) => {
            // Firefox reports the workers of its own PDF viewer as well.
            if (worker.url().startsWith('http')) workers.push(worker.url())
        })
        await page.goto(url)
        await expect(status(page)).toHaveText('idle')
        // Nothing of the engine loads before the first document.
        expect(requests).toEqual([])

        await page.getByRole('button', { name: 'Show' }).click()
        await expect(status(page)).toHaveText('done')
        await expect(page.getByTestId('pages')).toHaveText('2')
        const preview = page.locator('iframe[title="Invoice preview"]')
        await expect(preview).toHaveAttribute('src', /^blob:/)
        const before = await preview.getAttribute('src')
        await page.getByLabel('Customer').fill('Another Ltd')
        await expect(preview).not.toHaveAttribute('src', before ?? '')
        await expect(status(page)).toHaveText('done')

        // The hook and the preview share one worker, also for later renders.
        expect(workers).toHaveLength(1)
        expect(workers[0]).toMatch(/rentnerpdf_worker/)
    })

test('names the setup when the script is missing, and tries again', async ({
    page,
}) => {
    await page.route(/rentnerpdf_worker/, (route) =>
        route.fulfill({ status: 404, body: 'Not found' }),
    )
    await page.goto('/built-in.html')
    await page.getByRole('button', { name: 'Show' }).click()
    await expect(status(page)).toHaveText('failed')
    await expect(page.getByTestId('error')).toContainText(
        "add rentnerPdf() from '@rentnerkev/pdf/vite' to the plugins",
    )

    await page.unroute(/rentnerpdf_worker/)
    await page.getByLabel('Customer').fill('Another Ltd')
    await expect(status(page)).toHaveText('done')
    await expect(page.getByTestId('error')).toHaveText('')
})

test('names the file of the engine that did not load', async ({ page }) => {
    await page
        .context()
        .route(/rentnerpdf_wasm_bg/, (route) =>
            route.fulfill({ status: 404, body: 'Not found' }),
        )
    await page.goto('/built-in.html')
    await page.getByRole('button', { name: 'Show' }).click()
    await expect(status(page)).toHaveText('failed')
    await expect(page.getByTestId('error')).toContainText(
        /Cannot load the RentnerPDF WebAssembly engine from .*rentnerpdf_wasm_bg.*404/,
    )
})

test('createWorkerEngine() takes options without a worker', async ({
    page,
}) => {
    await openChecks(page, '/checks.html')
    expect(await runCheck(page, 'packageWorker')).toEqual({
        backend: 'wasm',
        header: '%PDF-',
        sameAsOwnWorker: true,
        fromDirectory: '%PDF-',
        ownFonts: '%PDF-',
    })
})
