import { defineConfig, devices } from '@playwright/test'

// The production build served by `vite preview`, in Chromium and Firefox.
// No cross-origin isolation headers: the worker engine must not need them.
const port = Number(process.env.PREVIEW_PORT ?? '4173')
const origin = `http://127.0.0.1:${port}`

// Playwright 1.65's Firefox interceptor misses download events on Windows,
// including ordinary HTTP attachments. Its legacy interceptor reports them.
if (process.platform === 'win32')
    process.env.PLAYWRIGHT_FIREFOX_LEGACY_DOWNLOADS ??= '1'

export default defineConfig({
    testDir: 'e2e',
    timeout: 60_000,
    expect: { timeout: 30_000 },
    fullyParallel: false,
    forbidOnly: true,
    retries: 0,
    reporter: process.env.CI ? [['list'], ['github']] : 'list',
    use: { baseURL: origin, trace: 'retain-on-failure' },
    projects: [
        {
            name: 'chromium',
            // Full Chromium includes the built-in PDF viewer used by PdfPreview.
            use: { ...devices['Desktop Chrome'], channel: 'chromium' },
        },
        {
            name: 'firefox',
            use: {
                ...devices['Desktop Firefox'],
                // Playwright otherwise displays an "Open PDF" placeholder in iframes.
                launchOptions: {
                    firefoxUserPrefs: { 'pdfjs.disabled': false },
                },
            },
        },
    ],
    webServer: {
        command: `node node_modules/vite/bin/vite.js preview --host 127.0.0.1 --port ${port} --strictPort`,
        url: `${origin}/`,
        reuseExistingServer: false,
        timeout: 60_000,
    },
})
