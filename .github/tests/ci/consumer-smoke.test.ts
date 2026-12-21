import { expect, test } from 'bun:test'
import {
    installCommand,
    registryConfig,
    runtimeCommand,
    smokeSource,
} from '../../scripts/ci/consumer-smoke.ts'

test('the installed package resolves its own optional native dependency', () => {
    const native = smokeSource('native')
    expect(native).toContain('createRequire(new URL(entry))')
    expect(native).toContain('bindings.size !== 1')
    expect(native).toContain('Main package contains native binaries')
    expect(native).toContain("auto.backend !== 'native'")
    expect(smokeSource('native', true)).toContain(
        'Platform package is visible outside its owning package',
    )
    expect(smokeSource('wasm')).toContain('@rentnerkev/pdf/wasm-binary')
})

test('omitted and foreign optional packages exercise auto and forced native', () => {
    for (const mode of ['omit-optional', 'foreign'] as const) {
        const source = smokeSource(mode)
        expect(source).toContain('bindings.size !== 0')
        expect(source).toContain("auto.backend !== 'wasm'")
        expect(source).toContain("createEngine({ backend: 'native' })")
    }
})

test('pins the package manager versions', () => {
    expect(installCommand('npm')[0]).toBe('npm')
    for (const manager of ['pnpm', 'yarn'] as const) {
        expect(installCommand(manager)).toEqual([
            'npm',
            'exec',
            '--yes',
            expect.stringMatching(/^--package=corepack@\d+\.\d+\.\d+$/),
            '--',
            'corepack',
            expect.stringMatching(
                new RegExp(`^${manager}@\\d+\\.\\d+\\.\\d+$`),
            ),
            'install',
        ])
    }
    expect(installCommand('npm', true)).toContain('--omit=optional')
    expect(installCommand('pnpm', true)).toContain('--no-optional')
    expect(installCommand('bun', true)).toContain('--omit=optional')
})

test('routes only the @rentnerkev scope to the local registry', () => {
    const registry = 'http://127.0.0.1:4873'
    for (const manager of ['npm', 'pnpm'] as const) {
        const config = registryConfig(manager, registry)
        expect(config.file).toBe('.npmrc')
        expect(config.content).toBe(
            '@rentnerkev:registry=http://127.0.0.1:4873/\n',
        )
    }
    const yarn = registryConfig('yarn', registry)
    expect(yarn.content).toContain(
        'npmScopes:\n  rentnerkev:\n    npmRegistryServer: "http://127.0.0.1:4873"',
    )
    expect(yarn.content).not.toMatch(/^npmRegistryServer/m)
    const bun = registryConfig('bun', registry)
    expect(bun.content).toBe(
        '[install.scopes]\nrentnerkev = "http://127.0.0.1:4873/"\n',
    )
})

test('the WebAssembly smoke also renders through the worker from the root', () => {
    const wasm = smokeSource('wasm')
    expect(wasm).toContain(
        "import { createEngine, createWorkerEngine, serveRenderWorker } from '@rentnerkev/pdf'",
    )
    expect(wasm).toContain(
        "import * as workerAlias from '@rentnerkev/pdf/worker'",
    )
    expect(wasm).toContain('createWorkerEngine({ worker: channel.port1,')
    expect(wasm).toContain('await worker.close()')
    expect(wasm).toContain("error.code !== 'ENGINE_CLOSED'")
    expect(smokeSource('native')).not.toContain('@rentnerkev/pdf/worker')
})

test('both smokes export, merge and report progress with the installed engines', () => {
    const native = smokeSource('native')
    expect(native).toContain(
        'await native.exportPages(source, { pages: exportedPages })',
    )
    expect(native).toContain(
        "const wasmEngine = await createEngine({ backend: 'wasm' })",
    )
    expect(native).toContain(
        "throw new Error('WebAssembly merged other bytes')",
    )
    for (const mode of ['wasm', 'omit-optional', 'foreign'] as const) {
        const source = smokeSource(mode)
        expect(source).toContain(
            'await engine.mergePdfs([exported, { pdf: source, pages: [1] }])',
        )
        expect(source).toContain(
            "throw new Error('The worker engine exported other bytes')",
        )
        expect(source).toContain('await worker.render(twoPages, { onProgress:')
    }
    for (const mode of ['native', 'wasm'] as const) {
        const source = smokeSource(mode)
        expect(source).toContain("error.code !== 'INVALID_PAGE_SELECTION'")
        expect(source).toContain("updates.at(-1)?.stage !== 'done'")
    }
})

test('both smokes check Engine.version against the package version', () => {
    const native = smokeSource('native')
    expect(native).toContain("createEngine({ backend: 'native' })")
    expect(native).toContain('engine.version')
    expect(native).not.toContain('engineVersion')
    const wasm = smokeSource('wasm')
    expect(wasm).toContain('const actual = engine.version')
    expect(wasm).toContain('actual !== process.argv[2]')
    expect(wasm).toContain('worker.version !== actual')
})

test('Deno runs the smoke with only the permissions the engine needs', () => {
    expect(runtimeCommand('node', false)).toEqual(['node', 'smoke.mjs'])
    expect(runtimeCommand('bun', true)).toEqual(['bun', 'smoke.mjs'])
    expect(runtimeCommand('deno', false)).toEqual([
        'deno',
        'run',
        '--allow-read',
        '--allow-env',
        '--allow-ffi',
        'smoke.mjs',
    ])
    expect(runtimeCommand('deno', true)).not.toContain('--allow-ffi')
    for (const mode of ['native', 'wasm'] as const) {
        const source = smokeSource(mode)
        expect(source).toContain("import process from 'node:process'")
        expect(source).toContain("import.meta.resolve('@rentnerkev/pdf')")
        expect(source).toContain("entry.endsWith('/dist/index.js')")
    }
    expect(smokeSource('wasm')).toContain(
        "import { Buffer } from 'node:buffer'",
    )
})
