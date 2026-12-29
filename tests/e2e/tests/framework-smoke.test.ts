import { expect, test } from 'bun:test'
import { existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import {
    clientLeaks,
    parseFrameworkOptions,
    presetRuntime,
    removeInstalledPackages,
} from '../scripts/framework-smoke.ts'
import { isPackageName, npmMetadataUrl } from '../scripts/local-registry.ts'

test('parses options with defaults for the fixture', () => {
    expect(parseFrameworkOptions([])).toEqual({
        index: resolve('packages/index.json'),
        presets: ['node-server', 'bun'],
        route: '/invoice.pdf',
        pages: 2,
        dev: false,
        relayNpm: false,
        example: false,
        env: {},
        browsers: ['chromium', 'firefox'],
        installBrowsers: false,
        withDependencies: false,
    })
    const options = parseFrameworkOptions([
        '--project',
        'copy',
        '--preset',
        'bun',
        '--route',
        '/api/invoices/RE-1',
        '--pages',
        '3',
        '--dev',
        '--relay-npm',
        '--env',
        'ORIGIN=http://127.0.0.1',
    ])
    expect(options).toMatchObject({
        project: resolve('copy'),
        presets: ['bun'],
        route: '/api/invoices/RE-1',
        pages: 3,
        dev: true,
        relayNpm: true,
        env: { ORIGIN: 'http://127.0.0.1' },
    })
})

test('parses the example check with its browser selection', () => {
    expect(
        parseFrameworkOptions([
            '--example',
            '--browser',
            'chromium',
            '--install-browsers',
            '--artifacts',
            'results',
        ]),
    ).toMatchObject({
        example: true,
        browsers: ['chromium'],
        installBrowsers: true,
        artifacts: resolve('results'),
    })
    expect(() =>
        parseFrameworkOptions(['--example', '--project', 'copy']),
    ).toThrow('--example runs with the fixture')
})

test('rejects unknown presets, page counts and env pairs', () => {
    expect(() => parseFrameworkOptions(['--preset', 'vercel'])).toThrow(
        'Unsupported --preset',
    )
    expect(() => parseFrameworkOptions(['--pages', '0'])).toThrow('--pages')
    expect(() => parseFrameworkOptions(['--env', '=x'])).toThrow(
        'Invalid --env',
    )
})

test('finds engine code, addons and development code in client files', () => {
    expect(
        clientLeaks([
            { path: 'assets/index.js', text: 'twMerge("rentnerpdf-widows")' },
            { path: 'assets/a.js', text: 'new NativeEngine(fonts)' },
            { path: 'assets/b.js', text: 'import("./pkg/rentnerpdf_wasm.js")' },
            { path: 'assets/c.node', text: '' },
            { path: 'assets/d.js', text: "Symbol.for('rentnerpdf.element')" },
            { path: 'assets/e.js', text: "'./rentnerpdf.linux-x64-gnu.node'" },
            {
                path: 'assets/f.js',
                text: "require('@rentnerkev/pdf-linux-x64-gnu')",
            },
            { path: 'assets/g.js', text: "on('rentnerpdf:document-change')" },
            { path: 'assets/rentnerpdf_worker-a1.js', text: 'serve()' },
        ]),
    ).toEqual([
        'assets/a.js: NativeEngine',
        'assets/b.js: rentnerpdf_wasm',
        'assets/c.node: native addon',
        'assets/e.js: rentnerpdf.linux-x64-gnu.node',
        'assets/f.js: @rentnerkev/pdf-linux-x64-gnu',
        'assets/g.js: rentnerpdf:document-change',
        'assets/rentnerpdf_worker-a1.js: rentnerpdf_worker',
    ])
})

test('runs each preset on its runtime', () => {
    expect(presetRuntime('node-server')).toBe('node')
    expect(presetRuntime('bun')).toBe('bun')
})

test('relays only valid package names to the npm registry', () => {
    expect(npmMetadataUrl('@rentnerkev/table')).toBe(
        'https://registry.npmjs.org/@rentnerkev%2ftable',
    )
    expect(npmMetadataUrl('react')).toBe('https://registry.npmjs.org/react')
    for (const name of ['react', '@rentnerkev/table', 'react-dom', 'a.b_c~d'])
        expect(isPackageName(name)).toBe(true)
    for (const name of [
        '',
        '@scope',
        '../etc/passwd',
        '@a/b/c',
        '//evil.example/x',
        'React',
        '@a/b?x=1',
    ])
        expect(isPackageName(name)).toBe(false)
})

test('removes installed RentnerPDF packages and nothing else', () => {
    const project = mkdtempSync(join(tmpdir(), 'rentnerpdf-project-'))
    try {
        const keep = [
            'node_modules/@rentnerkev/table',
            'node_modules/@rentnerkev/pdfkit-like',
            'node_modules/.bun/@rentnerkev+table@1.4.2',
            'node_modules/.bun/react@19.3.1',
        ]
        const drop = [
            'node_modules/@rentnerkev/pdf',
            'node_modules/@rentnerkev/pdf-win32-x64-msvc',
            'node_modules/.bun/@rentnerkev+pdf@0.0.0+ab9c01e4',
            'node_modules/.bun/@rentnerkev+pdf-linux-x64-gnu@0.0.0',
        ]
        for (const path of [...keep, ...drop])
            mkdirSync(join(project, path), { recursive: true })
        expect(removeInstalledPackages(project)).toHaveLength(drop.length)
        for (const path of keep)
            expect(existsSync(join(project, path))).toBe(true)
        for (const path of drop)
            expect(existsSync(join(project, path))).toBe(false)
    } finally {
        rmSync(project, { recursive: true, force: true })
    }
})
