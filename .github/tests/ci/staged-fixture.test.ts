import { expect, test } from 'bun:test'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    readOptional,
    routeScope,
    scopedBunfig,
} from '../../scripts/ci/staged-fixture.ts'

test('routes the scope to the local registry next to existing settings', () => {
    expect(scopedBunfig('', 'http://127.0.0.1:4873')).toBe(
        '\n[install.scopes]\nrentnerkev = "http://127.0.0.1:4873/"\n',
    )
    expect(scopedBunfig('[install]\nlinker = "isolated"', 'http://r')).toBe(
        '[install]\nlinker = "isolated"\n\n[install.scopes]\nrentnerkev = "http://r/"\n',
    )
    expect(() =>
        scopedBunfig('[install.scopes]\nother = "x"\n', 'http://r'),
    ).toThrow('already has')
})

test('reads a missing file as undefined', () => {
    const directory = mkdtempSync(join(tmpdir(), 'rentnerpdf-read-'))
    try {
        expect(readOptional(join(directory, 'bunfig.toml'))).toBeUndefined()
        writeFileSync(join(directory, 'bunfig.toml'), '[install]\n')
        expect(readOptional(join(directory, 'bunfig.toml'))).toBe('[install]\n')
    } finally {
        rmSync(directory, { recursive: true, force: true })
    }
})

test('routes the scope of a project and restores its bunfig', () => {
    const directory = mkdtempSync(join(tmpdir(), 'rentnerpdf-scope-'))
    const path = join(directory, 'bunfig.toml')
    try {
        const removeScope = routeScope(directory, 'http://r')
        expect(readFileSync(path, 'utf8')).toContain('rentnerkev = "http://r/"')
        removeScope()
        expect(readOptional(path)).toBeUndefined()
        writeFileSync(path, '[install]\n')
        const restore = routeScope(directory, 'http://r')
        expect(readFileSync(path, 'utf8')).toContain('[install.scopes]')
        restore()
        expect(readFileSync(path, 'utf8')).toBe('[install]\n')
    } finally {
        rmSync(directory, { recursive: true, force: true })
    }
})
