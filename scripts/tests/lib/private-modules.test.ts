import { describe, expect, test } from 'bun:test'
import { resolve } from 'node:path'

import { privateModules } from '../../lib/private-modules.ts'

function modulesOf(
    files: Readonly<Record<string, string>>,
    published: readonly string[] = [],
): string[] {
    const paths = Object.keys(files)
    const found = privateModules(
        resolve('index.js'),
        new Map(
            Object.entries(files).map(([path, code]) => [resolve(path), code]),
        ),
        published.map((path) => resolve(path)),
    )
    return paths.filter((path) => found.has(resolve(path)))
}

describe('privateModules', () => {
    test('finds what only the entry loads, at any depth', () => {
        const files = {
            'index.js': `export { a } from './a.js'`,
            'a.js': `import { b } from './lib/b.js'; export const a = b`,
            'lib/b.js': `import 'react'; export const b = 1`,
            'other.js': 'export const other = 1',
        }
        expect(modulesOf(files)).toEqual(['a.js', 'lib/b.js'])
    })

    test('keeps files that another module imports, with their imports', () => {
        const files = {
            'index.js': `export * from './a.js'; export * from './shared.js'`,
            'a.js': `export { deep } from './deep.js'; export const a = 1`,
            'shared.js': `export { deep } from './deep.js'`,
            'deep.js': 'export const deep = 1',
            'react.js': `export * from './shared.js'`,
        }
        expect(modulesOf(files)).toEqual(['a.js'])
    })

    test('keeps files that load on demand, with their imports', () => {
        const files = {
            'index.js': `export * from './a.js'; export * from './b.js'`,
            'a.js': `export const a = () => import('./later.js')`,
            'b.js': `export { c } from './c.js'`,
            'later.js': `export * from './c.js'`,
            'c.js': 'export const c = 1',
        }
        expect(modulesOf(files)).toEqual(['a.js', 'b.js'])
    })

    test('keeps published files and files next to their assets', () => {
        const files = {
            'index.js': `import './a.js'; import './font.js'; import './public.js'`,
            'a.js': 'export {}',
            'font.js': `export const url = new URL('./a.ttf', import.meta.url)`,
            'public.js': 'export {}',
        }
        expect(modulesOf(files, ['public.js'])).toEqual(['a.js'])
    })

    test('follows imports in a circle', () => {
        const files = {
            'index.js': `export { a } from './a.js'`,
            'a.js': `import { b } from './b.js'; export const a = () => b`,
            'b.js': `import { a } from './a.js'; export const b = () => a`,
        }
        expect(modulesOf(files)).toEqual(['a.js', 'b.js'])
    })
})
