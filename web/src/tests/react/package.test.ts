// React stays optional (D-07, D-09): the main package has no dependencies,
// `react` and `react-dom` are optional peers, and only the
// `@rentnerkev/pdf/react` entry imports them.
import { describe, expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import packageJson from '../../../../package.json' with { type: 'json' }

const source = fileURLToPath(new URL('../../', import.meta.url))

function sourceFiles(dir: string): string[] {
    return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const path = join(dir, entry.name)
        if (entry.isDirectory()) return sourceFiles(path)
        return /\.tsx?$/.test(entry.name) ? [path] : []
    })
}

describe('package', () => {
    test('exports the React entry with its types', () => {
        expect(packageJson.exports['./react']).toEqual({
            types: './dist/react.d.ts',
            import: './dist/react.js',
        })
    })

    test('declares react and react-dom as optional peers only', () => {
        expect(packageJson).not.toHaveProperty('dependencies')
        expect(packageJson.peerDependencies).toMatchObject({
            react: '^19.0.0',
            'react-dom': '^19.0.0',
        })
        expect(packageJson.peerDependenciesMeta).toMatchObject({
            react: { optional: true },
            'react-dom': { optional: true },
        })
    })

    test('only the React entry imports react', () => {
        const importers = sourceFiles(source)
            .map((file) => relative(source, file).replaceAll('\\', '/'))
            .filter(
                (file) =>
                    !file.startsWith('tests/') &&
                    !file.startsWith('react/') &&
                    // The pages of `vite dev` that import the React entry.
                    !file.startsWith('vite/page/') &&
                    file !== 'react.ts',
            )
            .filter((file) =>
                /from '(react|react-dom)(\/[^']*)?'/.test(
                    readFileSync(join(source, file), 'utf8'),
                ),
            )
        expect(importers).toEqual([])
    })
})
