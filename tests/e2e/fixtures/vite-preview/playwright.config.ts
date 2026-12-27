import { defineConfig, devices } from '@playwright/test'
import { base, basePort, devPort, origin, previewPort } from './e2e/servers.ts'

// The production build served by `vite preview`, in Chromium and Firefox.
// No cross-origin isolation headers: the worker engine must not need them.
// `engine-files.spec.ts` also uses a build with another `base` and `vite dev`.

/**
 * One Vite server on `port`, ready once it answers under `path`. Vite locks a
 * project for the first one.
 */
function server(command: string, port: number, path: string) {
    return {
        command: `node node_modules/vite/bin/vite.js ${command} --host 127.0.0.1 --port ${port} --strictPort --bypass-lock`,
        url: `${origin(port)}${path}`,
        reuseExistingServer: false,
        timeout: 60_000,
    }
}

export default defineConfig({
    testDir: 'e2e',
    timeout: 60_000,
    expect: { timeout: 30_000 },
    fullyParallel: false,
    forbidOnly: true,
    retries: 0,
    reporter: process.env.CI ? [['list'], ['github']] : 'list',
    use: { baseURL: origin(previewPort), trace: 'retain-on-failure' },
    projects: [
        {
            name: 'chromium',
            // Full Chromium includes the built-in PDF viewer used by PdfPreview.
            use: { ...devices['Desktop Chrome'], channel: 'chromium' },
        },
        { name: 'firefox', use: devices['Desktop Firefox'] },
    ],
    webServer: [
        server('preview', previewPort, '/'),
        server(`preview --base ${base} --outDir dist-app`, basePort, base),
        server(`dev --base ${base}`, devPort, base),
    ],
})
