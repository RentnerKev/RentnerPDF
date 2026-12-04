import { defineConfig, devices } from '@playwright/test'

// The playground in Chromium and Firefox, started by
// .github/scripts/ci/playground-e2e.ts:
// - STATIC_URL: the static build behind a plain file server below a
//   subpath, as a static host would serve it (no playground server),
// - DEV_URL: `bun run playground:dev` previewing the app in APP_DIR.
const staticUrl = process.env.STATIC_URL ?? 'http://127.0.0.1:4180/RentnerPDF/'
const devUrl = process.env.DEV_URL ?? 'http://127.0.0.1:4173/'

const browsers = [
    { name: 'chromium', use: devices['Desktop Chrome'] },
    { name: 'firefox', use: devices['Desktop Firefox'] },
]

export default defineConfig({
    testDir: 'e2e',
    timeout: 90_000,
    expect: { timeout: 30_000 },
    fullyParallel: false,
    workers: 1,
    forbidOnly: true,
    retries: 0,
    reporter: process.env.CI ? [['list'], ['github']] : 'list',
    use: { trace: 'retain-on-failure' },
    projects: browsers.flatMap(({ name, use }) => [
        {
            name: `static-${name}`,
            testMatch: 'static.spec.ts',
            use: { ...use, baseURL: staticUrl },
        },
        {
            name: `dev-${name}`,
            testMatch: 'dev.spec.ts',
            use: { ...use, baseURL: devUrl },
        },
    ]),
})
