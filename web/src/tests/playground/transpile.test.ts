// The playground transpiles the editor's document in the browser: types
// removed, JSX for the development runtime with the file and line of each
// element, and every line where it was in the editor.
import { describe, expect, test } from 'bun:test'
import { transpileDocument } from '../../../playground/src/lib/transpile/transpile.ts'

const source = `import { Document, Page, Text } from '@rentnerkev/pdf'

interface Props {
    readonly title: string
}

const title: Props['title'] = 'Hello'

export default (
    <Document title={title}>
        <Page>
            <Text className="p-4">{title satisfies string}</Text>
        </Page>
    </Document>
)
`

describe('transpileDocument', () => {
    test('keeps every line and records element sources', async () => {
        const result = await transpileDocument(source, 'invoice.tsx')
        if (!result.ok) throw new Error(JSON.stringify(result.errors))
        const lines = result.code.split('\n')
        expect(lines).toHaveLength(source.split('\n').length)
        expect(result.code).toContain(
            'import {jsxDEV as _jsxDEV} from "@rentnerkev/pdf/jsx-dev-runtime"',
        )
        expect(result.code).toContain('const _jsxFileName = "invoice.tsx"')
        expect(result.code).not.toContain('interface Props')
        // <Text> is on line 12 of the source and of the module.
        expect(lines[11]).toContain('_jsxDEV(Text')
        expect(result.code).toContain('lineNumber: 12')
    })

    test('reads .ts files without JSX', async () => {
        const result = await transpileDocument(
            'const size = <number>12\nexport default { pages: [{ children: [], size } ] }',
            'factories.ts',
        )
        expect(result).toMatchObject({ ok: true })
        if (result.ok) expect(result.code).not.toContain('jsxDEV')
    })

    test('returns syntax errors with line and column from 1', async () => {
        expect(
            await transpileDocument('const a = 1\nconst = 2\n', 'document.tsx'),
        ).toEqual({
            ok: false,
            errors: [{ message: 'Unexpected token', line: 2, column: 7 }],
        })
    })
})
