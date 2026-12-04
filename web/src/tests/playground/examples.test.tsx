// The playground's examples (web/playground/examples) are real modules:
// each one transpiles for the browser and renders natively without
// warnings, so the examples cannot rot.
import { beforeAll, describe, expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { transpileDocument } from '../../../playground/src/lib/transpile/transpile.ts'
import {
    createEngine,
    type Engine,
    isElement,
    type RenderInput,
} from '../../index.ts'
import { jsx } from '../../jsx-runtime.ts'
import type { Component } from '../../jsx/Types/element.ts'

const directory = new URL('../../../playground/examples/', import.meta.url)
const examples = readdirSync(directory).filter((file) => /\.tsx?$/.test(file))

let engine: Engine

beforeAll(async () => {
    engine = await createEngine({ backend: 'native' })
})

/** The default export as the playground renders it (see lib/document/load.ts). */
const renderInput = (value: unknown): RenderInput =>
    typeof value === 'function'
        ? jsx(value as Component<Record<string, never>>, {})
        : (value as RenderInput)

describe('playground examples', () => {
    test('there are examples', () => {
        expect(examples).toEqual(
            expect.arrayContaining([
                'invoice.tsx',
                'report.tsx',
                'data-table.tsx',
                'factories.ts',
            ]),
        )
    })

    test.each(examples)('%s transpiles for the browser', async (file) => {
        const source = readFileSync(new URL(file, directory), 'utf8')
        const result = await transpileDocument(source, file)
        if (!result.ok) throw new Error(JSON.stringify(result.errors))
        expect(result.code).toContain("from '@rentnerkev/pdf'")
        // Lines stay where they were, so problems point at the editor's lines.
        expect(result.code.split('\n')).toHaveLength(source.split('\n').length)
        if (file.endsWith('.tsx')) {
            expect(result.code).toContain(
                'from "@rentnerkev/pdf/jsx-dev-runtime"',
            )
            expect(result.code).toContain(`const _jsxFileName = "${file}"`)
        }
    })

    test.each(examples)('%s renders without warnings', async (file) => {
        const module = (await import(new URL(file, directory).href)) as {
            default: unknown
        }
        const input = renderInput(module.default)
        expect(
            isElement(input) ||
                Array.isArray((input as { pages?: unknown }).pages),
        ).toBe(true)
        const result = await engine.renderDetailed(input)
        expect(result.pageCount).toBeGreaterThan(0)
        expect(result.warnings).toEqual([])
    })

    test('syntax errors come back with their position', async () => {
        const result = await transpileDocument(
            'const a = <View>;\nexport default a',
            'document.tsx',
        )
        expect(result.ok).toBe(false)
        if (result.ok) return
        expect(result.errors[0]?.line).toBe(1)
        expect(typeof result.errors[0]?.message).toBe('string')
    })
})
