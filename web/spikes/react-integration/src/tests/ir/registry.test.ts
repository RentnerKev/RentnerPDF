import { expect, test } from 'bun:test'
import { createRegistry, encodeRows } from '../../ir/registry.ts'
import type { TableColumn } from '../../model/table.ts'

interface Item {
    name: string
    cents: number
    note?: string | Date
}

const columns: readonly TableColumn<Item>[] = [
    { key: 'name', header: 'Item' },
    { key: 'cents', header: 'Amount', sum: true },
    { key: 'note', header: 'Note' },
]

test('encodes rows row-major in column order', () => {
    const rows: Item[] = [
        { name: 'A', cents: 100 },
        { name: 'B', cents: -5, note: 'x' },
    ]
    expect(encodeRows(rows, columns)).toEqual([
        ['A', 100, null],
        ['B', -5, 'x'],
    ])
})

test('registers assets and data sets once per object identity', () => {
    const registry = createRegistry()
    const logo = new Uint8Array([1, 2, 3])
    const rows: Item[] = [{ name: 'A', cents: 1 }]
    expect(registry.asset(logo)).toBe(0)
    expect(registry.asset(logo)).toBe(0)
    expect(registry.asset(new Uint8Array([1, 2, 3]))).toBe(1)
    expect(registry.dataSet(rows, columns)).toBe(0)
    expect(registry.dataSet(rows, columns)).toBe(0)
    expect(registry.dataSet(rows, columns.slice(0, 2))).toBe(1)
    expect(registry.columnsJson(columns)).toBe(registry.columnsJson(columns))
    expect(JSON.parse(registry.sideChannel())).toEqual({
        data: [{ rows: [['A', 1, null]] }, { rows: [['A', 1]] }],
        assets: [{ kind: 'image' }, { kind: 'image' }],
    })
})
