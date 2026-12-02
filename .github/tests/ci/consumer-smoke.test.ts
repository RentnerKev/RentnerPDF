import { afterEach, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    installCommand,
    installedPlatformPackages,
    registryConfig,
    smokeSource,
} from '../../scripts/ci/consumer-smoke.ts'

const projects: string[] = []

function project(...directories: string[]): string {
    const root = mkdtempSync(join(tmpdir(), 'rentnerpdf-consumer-test-'))
    projects.push(root)
    for (const directory of directories)
        mkdirSync(join(root, directory), { recursive: true })
    return root
}

afterEach(() => {
    for (const root of projects.splice(0))
        rmSync(root, { recursive: true, force: true })
})

test('finds platform packages in hoisted node_modules layouts', () => {
    const root = project(
        'node_modules/@rentnerkev/pdf',
        'node_modules/@rentnerkev/pdf-linux-x64-gnu',
        'node_modules/@rentnerkev/pdf-wasm',
    )
    expect(installedPlatformPackages(root)).toEqual([
        '@rentnerkev/pdf-linux-x64-gnu',
    ])
})

test('finds platform packages in the pnpm store layout', () => {
    const root = project(
        'node_modules/.pnpm/@rentnerkev+pdf@1.2.3',
        'node_modules/.pnpm/@rentnerkev+pdf-linux-arm64-gnu@1.2.3',
    )
    expect(installedPlatformPackages(root)).toEqual([
        '@rentnerkev/pdf-linux-arm64-gnu',
    ])
})

test('reports an empty project', () => {
    expect(installedPlatformPackages(project())).toEqual([])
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

test('the WebAssembly smoke also renders through the worker subpath', () => {
    const wasm = smokeSource(true)
    expect(wasm).toContain("from '@rentnerkev/pdf/worker'")
    expect(wasm).toContain('createWorkerEngine({ worker: channel.port1 })')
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
    expect(wasm).toContain('engine.version !== actual')
    expect(wasm).toContain('worker.version !== actual')
})
