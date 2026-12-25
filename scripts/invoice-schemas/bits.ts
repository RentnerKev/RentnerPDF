/** The bits that numbers below `count` need. */
export function bitsFor(count: number) {
    return Math.max(1, Math.ceil(Math.log2(count)))
}

/**
 * Numbers of `width` bits as a little-endian bit stream, with two bytes of
 * padding so that every number can be read as three bytes.
 */
export function pack(values: readonly number[], width: number): number[] {
    const bytes = Array.from(
        { length: Math.ceil((values.length * width) / 8) + 2 },
        () => 0,
    )
    values.forEach((value, index) => {
        if (!Number.isInteger(value) || value < 0 || value >= 2 ** width)
            throw new Error(`${value} does not fit ${width} bits`)
        for (let bit = 0; bit < width; bit++)
            if ((value >> bit) & 1) {
                const position = index * width + bit
                bytes[position >> 3]! |= 1 << (position & 7)
            }
    })
    return bytes
}
