import { defineConfig, devices } from '@playwright/test'

// The TanStack Start example (examples/tanstack-start) in Chromium and
// Firefox. The consumer check builds it with Nitro's node-server preset,
// starts `.output/server/index.mjs` and passes its origin.

// Playwright 1.65 misses Firefox download events on Linux and Windows,
// even for HTTP attachments. Keep checking the real downloaded bytes.
process.env.PLAYWRIGHT_FIREFOX_LEGACY_DOWNLOADS ??= '1'

export default defineConfig({
    testDir: 'e2e',
    timeout: 60_000,
    expect: { timeout: 30_000 },
    fullyParallel: false,
    forbidOnly: true,
    retries: 0,
    reporter: process.env.CI ? [['list'], ['github']] : 'list',
    use: {
        baseURL: process.env.EXAMPLE_URL ?? 'http://127.0.0.1:3000',
        trace: 'retain-on-failure',
    },
    projects: [
        { name: 'chromium', use: devices['Desktop Chrome'] },
        { name: 'firefox', use: devices['Desktop Firefox'] },
    ],
})
