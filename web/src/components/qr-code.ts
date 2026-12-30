import { RentnerPdfError } from '../engine/errors.ts'
import { capacity } from '../qr/blocks.ts'
import { encodeQr } from '../qr/encode.ts'
import { outline } from '../qr/outline.ts'
import type { QrErrorCorrection } from '../qr/Types/qr.types.ts'
import { TINTED } from './tinted.ts'
import type { QrCodeProps, SvgAttributes } from './Types/props.types.ts'
import { forwardUnknown } from './unknown-properties.ts'

/** CSS pixels per module: 0.53 mm, which phones read from a hand's distance. */
const MODULE = 2
/** Modules that stay light around the code, as the standard asks for. */
const QUIET_ZONE = 4

function invalid(message: string): RentnerPdfError {
    return new RentnerPdfError('INVALID_DOCUMENT', `<QrCode>: ${message}`)
}

/** The bytes that the largest code holds in one segment. */
function mostBytes(level: QrErrorCorrection): number {
    return Math.floor((capacity(40, level) - 20) / 8)
}

function markup(
    value: string,
    level: QrErrorCorrection,
    quietZone: boolean,
): string {
    const code = encodeQr(value, level)
    if (code === undefined) {
        const { length } = new TextEncoder().encode(value)
        throw invalid(
            `the value is too long for a QR code: it has ${length} bytes, and errorCorrection="${level}" holds about ${mostBytes(level)}. Link to the content instead or, if a little is missing, lower errorCorrection`,
        )
    }
    const margin = quietZone ? QUIET_ZONE : 0
    const size = (code.size + 2 * margin) * MODULE
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"><path d="${outline(code, MODULE, margin)}"/></svg>`
}

/** The longest value that describes its code, in characters. */
const LONGEST_DESCRIPTION = 200

/**
 * What a screen reader says about a code without `alt`: its value, unless
 * nobody would want to hear it, such as a contact, a payment or a password.
 */
function descriptionOf(value: string): string {
    const isReadable =
        value.length <= LONGEST_DESCRIPTION && !/[\r\n]|^WIFI:/i.test(value)
    return isReadable ? value : 'QR code'
}

/** The props of the `Svg` that shows a QR code, for both runtimes and the factory. */
export function qrCodeParts(
    props: QrCodeProps,
): SvgAttributes & { readonly [TINTED]: true } {
    const {
        value,
        errorCorrection = 'M',
        quietZone = true,
        className,
        ...attributes
    } = props
    if (typeof value !== 'string' || value === '') {
        throw invalid(
            'value must be a text, such as "https://example.com"; an empty code leads nowhere',
        )
    }
    if (!/^[LMQH]$/u.test(errorCorrection)) {
        throw invalid('errorCorrection must be "L", "M", "Q" or "H"')
    }
    const isDescribed = props.alt !== undefined || props.role === 'artifact'
    return {
        ...attributes,
        ...(!isDescribed && { alt: descriptionOf(value) }),
        ...forwardUnknown('QrCode', props),
        // Next to a long text, a smaller code would be hard to read.
        className: ['shrink-0', className].filter(Boolean).join(' '),
        src: markup(value, errorCorrection, quietZone),
        [TINTED]: true,
    }
}
