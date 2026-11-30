import { expect, test } from 'bun:test'
import { createContext, forwardRef, memo } from 'react'
import { Document, Page, Text } from '../../react/index.ts'
import { walkToIr } from '../../walker/walk.ts'

const Memo = memo(function Memo({ label }: { label: string }) {
    return <Text>{label}</Text>
})
const Forwarded = forwardRef<never, { label: string }>(function Forwarded(
    { label },
    _ref,
) {
    return <Text>{label}</Text>
})

test('walks function, memo and forwardRef components without React', () => {
    const { ir } = walkToIr(
        <Document title="Walk">
            <Page>
                <Memo label="memo" />
                <Forwarded label="forward" />
                <>{['a', 1, null, false]}</>
            </Page>
        </Document>,
    )
    expect(ir.pages[0]?.c).toEqual([
        { t: 'text', c: ['memo'] },
        { t: 'text', c: ['forward'] },
        'a1',
    ])
})

test('rejects context providers, which need React', () => {
    const Theme = createContext('x')
    expect(() =>
        walkToIr(
            <Document>
                <Page>
                    <Theme value="y">
                        <Text>x</Text>
                    </Theme>
                </Page>
            </Document>,
        ),
    ).toThrow(/cannot render/)
})
