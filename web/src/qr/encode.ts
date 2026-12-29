// QR codes (ISO/IEC 18004, model 2) in plain TypeScript: a text becomes the
// smallest code that holds it with the error correction asked for.
import { capacity, codewords } from './blocks.ts'
import { modules } from './modules.ts'
import { characters, segmentBits } from './segments.ts'
import type { QrErrorCorrection, QrModules } from './Types/qr.types.ts'

/** The last version of each group with the same lengths of segments. */
const GROUPS = [9, 26, 40]

/**
 * Whether no code can hold `text`, even if it had nothing but digits: three
 * of them take ten bits. It saves the work and the memory for a huge text.
 */
function isTooLong(text: string, level: QrErrorCorrection): boolean {
    return (text.length * 10) / 3 > capacity(40, level)
}

/** The smallest QR code with `text`, or `undefined` if none can hold it. */
export function encodeQr(
    text: string,
    level: QrErrorCorrection,
): QrModules | undefined {
    if (isTooLong(text, level)) return undefined
    const content = characters(text)
    let version = 1
    for (const [group, last] of GROUPS.entries()) {
        const bits = segmentBits(content, group)
        for (; version <= last; version++) {
            if (bits.length <= capacity(version, level)) {
                return modules(codewords(bits, version, level), version, level)
            }
        }
    }
    return undefined
}
