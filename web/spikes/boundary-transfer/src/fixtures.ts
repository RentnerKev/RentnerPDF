import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import { encodeBinary } from './encoders/binary.ts'
import { encodeColumnar } from './encoders/columnar.ts'
import { encodeJson } from './encoders/json.ts'
import { encodeMsgpack } from './encoders/msgpack.ts'
import { document, page, table, text, view } from './ir/factories.ts'
import { fixturesDir } from './paths.ts'

/**
 * Writes the contract fixtures used by the Rust tests: one small document
 * with edge cases, encoded by each JavaScript encoder.
 */

const rows = [
    { item: 'Größe M', note: 'plain', qty: 2, cents: 129_900 },
    { item: 'Emoji 📄', note: '"quoted" \\ back\\slash', qty: 1, cents: -500 },
    {
        item: '',
        note: 'line\nbreak\ttab',
        qty: 0,
        cents: 9_007_199_254_740_991,
    },
    { item: '€ Pauschale', note: 'ASCII', qty: 3, cents: 0 },
]

const sample = document('Fixture “sample”', [
    page({ className: 'p-12 text-sm' }, [
        view(
            {
                className: 'flex justify-between',
                style: {
                    w: 120.5,
                    h: 40,
                    p: 8,
                    m: 4,
                    fs: 10.25,
                    fw: 600,
                    color: '#374151',
                    bg: '#f9fafb',
                },
                role: 'figure',
            },
            [
                text({ role: 'h1', className: 'text-xl' }, 'Rechnung 📄'),
                text({}, 'Tab\tand "quotes"'),
            ],
        ),
        table({
            className: 'odd:bg-gray-50',
            data: rows,
            columns: [
                { key: 'item', header: 'Artikel', width: 120 },
                { key: 'note', header: 'Notiz' },
                { key: 'qty', header: 'Menge', align: 'end' },
                { key: 'cents', header: 'Betrag', width: 70, align: 'end' },
            ],
        }),
    ]),
    page({}, [text({ role: 'p' }, 'Second page')]),
])

const columnar = encodeColumnar(sample)
mkdirSync(fixturesDir, { recursive: true })
writeFileSync(join(fixturesDir, 'sample.json'), encodeJson(sample))
writeFileSync(
    join(fixturesDir, 'sample.columnar.json'),
    JSON.stringify({
        json: columnar.json,
        text: new TextDecoder().decode(columnar.text),
        ends: [...columnar.ends],
        numbers: [...columnar.numbers],
    }),
)
writeFileSync(join(fixturesDir, 'sample.bin'), encodeBinary(sample))
writeFileSync(join(fixturesDir, 'sample.msgpack'), encodeMsgpack(sample))
console.log(`wrote fixtures to ${fixturesDir}`)
