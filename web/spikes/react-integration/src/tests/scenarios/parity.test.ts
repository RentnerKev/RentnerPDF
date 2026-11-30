import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import path from 'node:path'

const scenarios = path.resolve(import.meta.dir, '../../scenarios')

function body(file: string): string {
    const source = readFileSync(path.join(scenarios, file), 'utf8')
    const marker = source.indexOf('// scenario-body:')
    expect(marker).toBeGreaterThan(0)
    // Skip the marker line itself; it names the sibling file.
    return source.slice(source.indexOf('\n', marker) + 1)
}

test('own-runtime and React scenarios differ only in pragma and imports', () => {
    expect(body('own/documents.tsx')).toBe(body('react/documents.tsx'))
})
