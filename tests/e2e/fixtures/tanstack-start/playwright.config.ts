import { defineConfig, devices } from '@playwright/test'

// The TanStack Start example (examples/tanstack-start) in Chromium and
// Firefox. The consumer check builds it with Nitro's node-server preset,
// starts `.output/server/index.mjs` and passes its origin. The tests in
// `document-changes.spec.ts` run on this app itself in `vite dev`.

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
