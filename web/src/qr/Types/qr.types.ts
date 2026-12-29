/**
 * How much of a QR code can be covered or damaged before nobody can read it:
 * about 7 % (`L`), 15 % (`M`), 25 % (`Q`) or 30 % (`H`).
 */
export type QrErrorCorrection = 'L' | 'M' | 'Q' | 'H'

/** The modules of a QR code without the quiet zone around it. */
export interface QrModules {
    /** Modules per side, 21 to 177. */
    readonly size: number
    /** One byte per module, row by row: 1 for a dark one. */
    readonly dark: Uint8Array
}

/** Bits in the order in which the code takes them, one per entry. */
export type Bits = number[]
