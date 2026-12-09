// `createElement` from the package root: the automatic JSX transforms
// (TypeScript, Babel, esbuild, Sucrase) import it for a `key` after a props
// spread and call it with React's classic signature. The tests call it as
// they emit it; Bun's own transpiler binds React's createElement in this
// repository instead.
import { describe, expect, test } from 'bun:test'
import {
    createElement,
    Document,
    Page,
    renderToIrSync,
    Text,
    View,
} from '../../index.ts'

const rows = [
    { id: 'a', className: 'text-sm' },
    { id: 'b', className: 'font-bold' },
]

describe('createElement', () => {
    test('a key after a props spread builds the same document', () => {
        // TypeScript's output for `<View {...props} key={id}>…</View>`.
        const spread = renderToIrSync(
            <Document>
                <Page>
                    {rows.map(({ id, ...props }) =>
                        createElement(
                            View,
                            { ...props, key: id },
                            <Text>{id}</Text>,
                        ),
                    )}
                </Page>
            </Document>,
        )
        const plain = renderToIrSync(
            <Document>
                <Page>
                    {rows.map(({ id, className }) => (
                        <View key={id} className={className}>
                            <Text>{id}</Text>
                        </View>
                    ))}
                </Page>
            </Document>,
        )
        expect(spread).toEqual(plain)
    })

    test('takes children as arguments and drops the reserved props', () => {
        // What development transforms (Sucrase, Babel) pass.
        const props = {
            className: 'text-sm',
            key: 'k',
            __self: undefined,
            __source: { fileName: 'invoice.tsx', lineNumber: 3 },
        }
        expect(createElement(Text, props, 'a', 'b')).toMatchObject({
            type: Text,
            props: { className: 'text-sm', children: ['a', 'b'] },
            source: { fileName: 'invoice.tsx', lineNumber: 3 },
        })
        const one = createElement(Text, { key: 'k' }, 'a')
        expect(one.props).toEqual({ children: 'a' })
        expect(one.source).toBeUndefined()
        expect(
            createElement(Text, { children: 'kept', key: null }).props,
        ).toEqual({ children: 'kept' })
    })
})
