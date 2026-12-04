import { expect, test } from 'bun:test'
import {
    installCommand,
    registryConfig,
    runtimeCommand,
    smokeSource,
} from '../../scripts/ci/consumer-smoke.ts'

test('both smokes use engines bundled inside the same package', () => {
    expect(smokeSource(false)).toContain('dist/native/rentnerpdf.')
    expect(smokeSource(true)).toContain('@rentnerkev/pdf/wasm-binary')
})

test('pins the package manager versions', () => {
    expect(installCommand('npm')[0]).toBe('npm')
    expect(installCommand('pnpm')[1]).toMatch(/^pnpm@\d+\.\d+\.\d+$/)
    expect(installCommand('yarn')[1]).toMatch(/^yarn@\d+\.\d+\.\d+$/)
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
    const wasm = smokeSource(true)
    expect(wasm).toContain(
        "import { createEngine, createWorkerEngine, serveRenderWorker } from '@rentnerkev/pdf'",
    )
    expect(wasm).toContain(
        "import * as workerAlias from '@rentnerkev/pdf/worker'",
    )
    expect(wasm).toContain('createWorkerEngine({ worker: channel.port1,')
    expect(wasm).toContain('await worker.close()')
    expect(wasm).toContain("error.code !== 'ENGINE_CLOSED'")
    expect(smokeSource(false)).not.toContain('@rentnerkev/pdf/worker')
})

test('both smokes check Engine.version against the package version', () => {
    const native = smokeSource(false)
    expect(native).toContain("createEngine({ backend: 'native' })")
    expect(native).toContain('engine.version')
    expect(native).not.toContain('engineVersion')
    const wasm = smokeSource(true)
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
    for (const wasm of [false, true]) {
        const source = smokeSource(wasm)
        expect(source).toContain("import process from 'node:process'")
        expect(source).toContain("import.meta.resolve('@rentnerkev/pdf')")
        expect(source).toContain("entry.endsWith('/dist/index.js')")
    }
    expect(smokeSource(true)).toContain("import { Buffer } from 'node:buffer'")
})
