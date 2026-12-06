const bmpSize = 0x10000
const latin1Size = 256

interface Pages {
    readonly shift: number
    readonly index: number[]
    readonly blocks: number[]
}

function pages(values: Uint8Array, shift: number): Pages | undefined {
    const width = 1 << shift
    // Keep Latin-1 contiguous at the front for callers reading ASCII bytes.
    const blocks = Array.from(values.subarray(0, latin1Size))
    const index = []
    const seen = new Map<string, number>()
    for (let code = 0; code < bmpSize; code += width) {
        const block = values.subarray(code, code + width)
        const key = block.join(',')
        let id = seen.get(key)
        if (id === undefined) {
            id = code < latin1Size ? code / width : blocks.length / width
            if (id > 255) return undefined
            if (code >= latin1Size) blocks.push(...block)
            seen.set(key, id)
        }
        index.push(id)
    }
    return { shift, index, blocks }
}

export function rows(
    values: number[] | Uint8Array,
    columns: number,
    format: (value: number) => string = String,
    indent = '        ',
): string {
    const lines: string[] = []
    for (let start = 0; start < values.length; start += columns)
        lines.push(
            `${indent}${Array.from(
                values.slice(start, start + columns),
                format,
            ).join(', ')},`,
        )
    return lines.join('\n')
}

/** Serialize deduplicated BMP pages and packed supplementary change points. */
export function compactProperty(values: Uint8Array, indent = ''): string {
    if (values.length !== 0x110000)
        throw new Error('Unicode property must cover all code points')
    let best: Pages | undefined
    for (const shift of [8, 7, 6, 5, 4]) {
        const candidate = pages(values, shift)
        if (
            candidate &&
            (!best ||
                candidate.index.length + candidate.blocks.length <
                    best.index.length + best.blocks.length)
        )
            best = candidate
    }
    if (!best) throw new Error('Unicode property exceeds the BMP page budget')
    const supplementary: number[] = []
    let previous = -1
    for (let code = bmpSize; code < values.length; code++) {
        const property = values[code]
        if (property === undefined) throw new Error('Missing Unicode property')
        if (property !== previous) {
            supplementary.push((code << 8) | property)
            previous = property
        }
    }
    const fields = `${indent}    `
    const entries = `${fields}    `
    return [
        'Property {',
        `${fields}shift: ${best.shift},`,
        `${fields}pages: &[`,
        rows(best.index, 24, String, entries),
        `${fields}],`,
        `${fields}blocks: &[`,
        rows(best.blocks, 24, String, entries),
        `${fields}],`,
        `${fields}supplementary: &[`,
        rows(
            supplementary,
            7,
            (value) => `0x${value.toString(16).padStart(8, '0')}`,
            entries,
        ),
        `${fields}],`,
        `${indent}}`,
    ].join('\n')
}
