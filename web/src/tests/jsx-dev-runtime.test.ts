import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { View } from '../index.ts'
import { jsxDEV } from '../jsx-dev-runtime.ts'
import { sourceOf } from '../jsx/source.ts'

const lineOf = (marker: string): number =>
    readFileSync(import.meta.path, 'utf8')
        .split(/\r?\n/)
        .findIndex((line) => line.includes(marker)) + 1

describe('jsxDEV', () => {
    test('keeps the source location the transform passes', () => {
        const source = {
            fileName: 'invoice.tsx',
            lineNumber: 3,
            columnNumber: 5,
        }
        const element = jsxDEV(View, {}, undefined, false, source)
        expect(element.source).toBe(source)
        expect(sourceOf(element)).toBe(source)
    })

    test('falls back to the call site without a usable location', () => {
        const withoutSource = jsxDEV(View, {}) // marker: no source
        const emptyFile = jsxDEV(View, {}, undefined, false, {
            fileName: '', // marker: empty file name
            lineNumber: 1,
        })
        expect(withoutSource.source).toBeUndefined()
        expect(sourceOf(withoutSource)).toEqual({
            fileName: import.meta.path,
            lineNumber: lineOf('marker: no source'),
            columnNumber: 31,
        })
        expect(sourceOf(emptyFile)).toMatchObject({
            fileName: import.meta.path,
            lineNumber: lineOf('marker: empty file name') - 1,
        })
    })
})
