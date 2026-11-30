import { afterEach, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    installCommand,
    installedPlatformPackages,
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
        'node_modules/.pnpm/@rentnerkev+pdf-darwin-arm64@1.2.3',
    )
    expect(installedPlatformPackages(root)).toEqual([
        '@rentnerkev/pdf-darwin-arm64',
    ])
})

test('reports an empty project', () => {
    expect(installedPlatformPackages(project())).toEqual([])
})

test('pins package manager versions and uses the local registry', () => {
    expect(installCommand('npm', 'http://127.0.0.1:1')).toContain(
        'http://127.0.0.1:1',
    )
    expect(installCommand('pnpm', 'http://127.0.0.1:1')[1]).toMatch(
        /^pnpm@\d+\.\d+\.\d+$/,
    )
    expect(installCommand('yarn', 'http://127.0.0.1:1')[1]).toMatch(
        /^yarn@\d+\.\d+\.\d+$/,
    )
})
