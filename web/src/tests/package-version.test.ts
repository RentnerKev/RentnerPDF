import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import packageJson from '../../../package.json' with { type: 'json' }
import { packageVersion } from '../package-version.ts'

test('names the version of the package and of its engine', () => {
    const cargo = readFileSync(
        new URL('../../../core/Cargo.toml', import.meta.url),
        'utf8',
    )
    const engine = /^\[package\][^[]*?^version = "([^"]+)"/m.exec(cargo)?.[1]
    expect(packageVersion).toBe(packageJson.version)
    expect(engine).toBe(packageVersion)
})
