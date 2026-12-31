import { expect, type Page, test } from '@playwright/test'
import { base, basePort, devPort, origin } from './servers.ts'
import { openChecks, runCheck } from './worker-helpers.ts'

// The worker that the package brings: `usePdf()`, `<PdfPreview>` and
// `createWorkerEngine()` without a worker file. The Vite plugin serves its
// script like the other engine files.

const engineFile = /rentnerpdf_(?:worker|wasm)|NotoSans/

function status(page: Page) {
    return page.getByTestId('status')
}

/** The pages of the live preview. */
function preview(page: Page) {
    return page.getByRole('region', { name: 'Invoice preview' })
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
    for (const { documents, query } of [
        { documents: 'own components', query: '' },
        { documents: 'React components', query: '?react' },
    ])
        test(`${name} renders ${documents} without a worker file or an engine`, async ({
            page,
        }) => {
            const requests = engineRequests(page)
            const workers: string[] = []
            page.on('worker', (worker) => workers.push(worker.url()))
            await page.goto(`${url}${query}`)
            await expect(status(page)).toHaveText('idle')
            await expect(page.getByTestId('fallback')).toBeVisible()
            // Nothing of the engine loads before the first document.
            expect(requests).toEqual([])

            await page.getByRole('button', { name: 'Show' }).click()
            await expect(status(page)).toHaveText('done')
            await expect(page.getByTestId('pages')).toHaveText('2')
            await expect(page.getByTestId('fallback')).toHaveCount(0)
            await expect(preview(page)).toContainText('Example Ltd')
            await page.getByLabel('Customer').fill('Another Ltd')
            await expect(preview(page)).toContainText('Another Ltd')
            await expect(preview(page)).not.toContainText('Example Ltd')
            await expect(status(page)).toHaveText('done')

            // The context of the document stays in the document.
            await expect(page.getByTestId('currency')).toHaveText(
                'Another Ltd: none',
            )

            // The hook and the preview share one worker, also for later renders.
            expect(workers).toHaveLength(1)
            expect(workers[0]).toMatch(/rentnerpdf_worker/)
        })

test('a failing React document keeps the previous pages', async ({ page }) => {
    await page.goto('/built-in.html?react')
    await page.getByRole('button', { name: 'Show' }).click()
    await expect(preview(page)).toContainText('Example Ltd')
    await page.getByLabel('Broken document').check()
    await expect(status(page)).toHaveText('failed')
    await expect(page.getByTestId('error')).toContainText(
        'the asset is not a PNG, JPEG, GIF or WebP image',
    )
    await expect(preview(page)).toContainText('Example Ltd')
    await page.getByLabel('Broken document').uncheck()
    await expect(status(page)).toHaveText('done')
    await expect(page.getByTestId('error')).toHaveText('')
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
