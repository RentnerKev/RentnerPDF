import { expect, test } from 'bun:test'
import { existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    copiedLinkTarget,
    parseNextjsOptions,
    routes,
} from '../../scripts/ci/nextjs-smoke.ts'

const fixture = fileURLToPath(
    new URL('../../fixtures/nextjs/', import.meta.url),
)

test('parses the package index and the browser selection', () => {
    expect(parseNextjsOptions([])).toEqual({
        index: resolve('packages/index.json'),
        browsers: ['chromium', 'firefox'],
        installBrowsers: false,
        withDependencies: false,
    })
    expect(
        parseNextjsOptions([
            '--index',
            'out/index.json',
            '--browser',
            'chromium',
            '--install-browsers',
            '--artifacts',
            'results',
        ]),
    ).toEqual({
        index: resolve('out/index.json'),
        browsers: ['chromium'],
        installBrowsers: true,
        withDependencies: false,
        artifacts: resolve('results'),
    })
})

test('each checked route exists in the fixture', () => {
    const sources: Record<string, string> = {
        '/invoice.pdf': 'app/invoice.pdf/route.tsx',
        '/api/report': 'pages/api/report.ts',
    }
    expect(routes.map((route): string => route.path)).toEqual(
        Object.keys(sources),
    )
    for (const source of Object.values(sources))
        expect(existsSync(join(fixture, source))).toBe(true)
})

test('maps package links of the standalone output into its copy', () => {
    const roots = {
        standalone: resolve('/app/.next/standalone'),
        project: resolve('/app'),
        copy: resolve('/deploy'),
    }
    // A relative link inside the output, and Bun's absolute junction into
    // the project on Windows, which the output mirrors.
    expect(
        copiedLinkTarget(
            resolve(
                '/app/.next/standalone/node_modules/.bun/next/node_modules/next',
            ),
            roots,
        ),
    ).toBe(resolve('/deploy/node_modules/.bun/next/node_modules/next'))
    expect(
        copiedLinkTarget(resolve('/app/node_modules/.bun/react'), roots),
    ).toBe(resolve('/deploy/node_modules/.bun/react'))
    expect(() => copiedLinkTarget(resolve('/elsewhere/react'), roots)).toThrow(
        'links outside itself',
    )
})
