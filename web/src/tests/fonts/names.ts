// Gives fonts other names and another weight for tests, like the files of web
// fonts that name each weight as a family of its own.
import { concat, readTables, table, view, writeFont } from './sfnt.ts'

export interface FontNames {
    readonly family: string
    readonly postScript: string
    readonly weight: number
}

function nameTable(names: readonly (readonly [number, string])[]): Uint8Array {
    const texts = names.map(([, text]) => {
        const bytes = new Uint8Array(text.length * 2)
        for (let index = 0; index < text.length; index += 1) {
            view(bytes).setUint16(index * 2, text.charCodeAt(index))
        }
        return bytes
    })
    const head = new Uint8Array(6 + names.length * 12)
    const header = view(head)
    header.setUint16(2, names.length)
    header.setUint16(4, head.length)
    let offset = 0
    for (const [index, [id]] of names.entries()) {
        const length = texts[index]?.length ?? 0
        // Windows, Unicode, American English.
        const record = [3, 1, 0x04_09, id, length, offset]
        for (const [field, value] of record.entries()) {
            header.setUint16(6 + index * 12 + field * 2, value)
        }
        offset += length
    }
    return concat([head, ...texts])
}

export function renamed(font: Uint8Array, names: FontNames): Uint8Array {
    const tables = new Map(readTables(font))
    const os2 = table(tables, 'OS/2').slice()
    view(os2).setUint16(4, names.weight)
    tables.set('OS/2', os2)
    tables.set(
        'name',
        nameTable([
            [1, names.family],
            [2, 'Regular'],
            [6, names.postScript],
        ]),
    )
    return writeFont(tables)
}
