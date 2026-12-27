// The short forms of `totals` and `runningTotals` mean the same as their
// objects: the same IR and the same bytes, with the own JSX runtime, the
// factories and React. A `sum` that no row shows is a warning.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    Cell,
    createEngine,
    Document,
    document,
    type Engine,
    Page,
    page,
    type PdfElement,
    renderToIrSync,
    Row,
    type RunningTotals,
    type RunningTotalsInput,
    Table,
    table,
    type TableColumn,
    type TableTotals,
} from '../../index.ts'
import { renderToPdf, renderToPdfDetailed } from '../../react.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

interface Booking {
    readonly text: string
    readonly cents: number
}

const bookings: Booking[] = Array.from({ length: 60 }, (_, index) => ({
    text: `Booking ${index + 1}`,
    cents: index * 1_250 - 9_999,
}))

const columns = [
    { key: 'text', header: 'Text', width: '1fr' },
    { key: 'cents', header: 'Amount', width: '30mm', sum: true },
] satisfies TableColumn<Booking>[]

/** A data table over several pages, or an element table without `totals`. */
function ledger(
    runningTotals?: RunningTotalsInput,
    totals?: string | TableTotals,
): PdfElement {
    return (
        <Document>
            <Page size="A5" className="p-[15mm]">
                <Table
                    data={bookings}
                    columns={columns}
                    {...(runningTotals !== undefined && { runningTotals })}
                    {...(totals !== undefined && { totals })}
                />
            </Page>
        </Document>
    )
}

function elementLedger(runningTotals?: RunningTotalsInput): PdfElement {
    return (
        <Document>
            <Page size="A5" className="p-[15mm]">
                <Table
                    columns={[{ width: '1fr' }, { sum: true }]}
                    {...(runningTotals !== undefined && { runningTotals })}
                >
                    {bookings.map(({ text, cents }) => (
                        <Row>
                            <Cell>{text}</Cell>
                            <Cell value={cents} />
                        </Row>
                    ))}
                </Table>
            </Page>
        </Document>
    )
}

const both: RunningTotals = {
    carryForwardLabel: 'Subtotal',
    broughtForwardLabel: 'Subtotal',
}
const className = 'italic'

/** What is written, and the labels it means. */
const runningForms: [string, RunningTotalsInput, RunningTotals][] = [
    ['a string', 'Subtotal', both],
    ['a label', { label: 'Subtotal' }, both],
    [
        'a label with classes',
        { label: 'Subtotal', className },
        { ...both, className },
    ],
    [
        'a label and one of a row',
        { label: 'Subtotal', broughtForwardLabel: 'So far' },
        { ...both, broughtForwardLabel: 'So far' },
    ],
    [
        'a label and both of the rows',
        { ...both, label: 'Unused', className },
        { ...both, className },
    ],
    ['an empty string', '', { carryForwardLabel: '', broughtForwardLabel: '' }],
]

let native: Engine
let wasm: Engine

beforeAll(async () => {
    native = await createEngine({ backend: 'native' })
    wasm = await createEngine({ backend: 'wasm' })
})

afterAll(async () => {
    await native.close()
    await wasm.close()
})

/** `short` renders the bytes of `long` with both runtimes and both engines. */
async function expectSame(short: PdfElement, long: PdfElement): Promise<void> {
    expect(renderToIrSync(short)).toEqual(renderToIrSync(long))
    for (const engine of [native, wasm]) {
        // eslint-disable-next-line no-await-in-loop -- one render per engine
        const [expected, own, react] = await Promise.all([
            engine.render(long),
            engine.render(short),
            renderToPdf(toReact(short), { engine }),
        ])
        expect(same(own, expected)).toBe(true)
        expect(same(react, expected)).toBe(true)
    }
}

describe('labels of totals and running totals', () => {
    test.each(runningForms)('running totals: %s', async (_, short, long) => {
        await expectSame(ledger(short, 'Total'), ledger(long, 'Total'))
        await expectSame(elementLedger(short), elementLedger(long))
    })

    test('a string is the label of the totals row', async () => {
        await expectSame(
            ledger(undefined, 'Total'),
            ledger(undefined, { label: 'Total' }),
        )
    })

    test('the factories take the same forms', () => {
        for (const [, short, long] of runningForms) {
            const built: unknown = document({}, [
                page({ size: 'A5', className: 'p-[15mm]' }, [
                    table({
                        data: bookings,
                        columns,
                        runningTotals: short,
                        totals: 'Total',
                    }),
                ]),
            ])
            expect(built).toEqual(
                renderToIrSync(ledger(long, { label: 'Total' })),
            )
        }
    })

    test('running totals without a label are an error', async () => {
        const missing = ledger({ className } as unknown as RunningTotals)
        for (const render of [
            native.render(missing),
            renderToPdf(toReact(missing), { engine: native }),
        ]) {
            // eslint-disable-next-line no-await-in-loop -- one error per runtime
            await expect(render).rejects.toThrow('carryForwardLabel')
        }
    })
})

describe('a sum that no row shows', () => {
    const warning = {
        code: 'NO_EFFECT',
        message:
            '`sum` has no effect: set `runningTotals` on the table, or `totals` if the table has `data`',
        path: 'pages[0].children[0].columns[1].sum',
    }

    test('warns, also in strict mode', async () => {
        const strict = await createEngine({ backend: 'native', strict: true })
        try {
            for (const engine of [native, wasm, strict]) {
                for (const element of [ledger(), elementLedger()]) {
                    // eslint-disable-next-line no-await-in-loop -- one render per engine
                    const [own, react] = await Promise.all([
                        engine.renderDetailed(element),
                        renderToPdfDetailed(toReact(element), { engine }),
                    ])
                    expect(own.warnings).toEqual([
                        expect.objectContaining(warning),
                    ])
                    expect(react.warnings).toEqual([
                        expect.objectContaining(warning),
                    ])
                }
            }
        } finally {
            await strict.close()
        }
    })

    test('does not warn with a row that shows it', async () => {
        for (const element of [
            ledger('Subtotal'),
            ledger(undefined, 'Total'),
            elementLedger('Subtotal'),
        ]) {
            for (const engine of [native, wasm]) {
                // eslint-disable-next-line no-await-in-loop -- one render per engine
                const { warnings } = await engine.renderDetailed(element)
                expect(warnings).toEqual([])
            }
        }
    })
})
