// The `encryption` of a render, export or merge as it crosses into an engine:
// the prepared passwords and the permissions as the bits of the entry `P`.
import type { DocumentInput } from '../ir/Types/input.types.ts'
import { throwIfAborted } from './abort.ts'
import { engineError } from './errors.ts'
import { normalizePassword } from './password.ts'
import type {
    Backend,
    BackendEncryption,
    BackendProgress,
    BackendRenderResult,
} from './Types/backend.types.ts'
import type { PdfEncryption, PdfPermissions } from './Types/encryption.types.ts'

/** Readers ignore the rest of a longer password (ISO 32000-2, 7.6.4.3.3). */
const MAX_PASSWORD_BYTES = 127

/** Control, private and unassigned characters and the others of RFC 4013. */
const forbidden = /[\p{C}\u2028\u2029\u2ff0-\u2ffb\ufffc\ufffd]/u

/** Right-to-left letters, table D.1 of RFC 3454. */
const rightToLeft =
    /[\u05be\u05c0\u05c3\u05d0-\u05f4\u061b-\u064a\u066d-\u066f\u0671-\u06d5\u06dd\u06e5\u06e6\u06fa-\u0710\u0712-\u072c\u0780-\u07a5\u07b1\ufb1d\ufb1f-\ufd3d\ufd50-\ufdfc\ufe70-\ufefc]/u

/**
 * Left-to-right characters, table D.2 of RFC 3454. Besides letters, these are
 * vowel signs, digits and symbols of many scripts, but not `0` to `9`.
 */
const leftToRight =
    /(?![\u02b9\u02ba\u02c6-\u02cf\u02ec\u1734\u2132\u302e\u302f])[\p{L}\p{Mc}\p{Nl}\u0482\u055a-\u0589\u0964-\u0970\u09e6-\u09ef\u09f4-\u09fa\u0a66-\u0a6f\u0ae6-\u0aef\u0b66-\u0b70\u0be7-\u0bf2\u0c66-\u0c6f\u0ce6-\u0cef\u0d66-\u0d6f\u0df4\u0e4f-\u0e5b\u0ed0-\u0f17\u0f1a-\u0f34\u0f36\u0f38\u0f85\u0fbe-\u0fc5\u0fc7-\u0fcf\u1040-\u104f\u10fb-\u166e\u16eb-\u16ed\u1735\u1736\u17b4\u17b5\u17d4-\u17da\u17e0-\u17e9\u1810-\u1886\u2336-\u237a\u2395\u3190-\u327f\u{10320}-\u{1d15d}\u{1d16a}-\u{1d16c}\u{1d183}\u{1d184}\u{1d18c}-\u{1d1a9}\u{1d1ae}-\u{1d1dd}]/u

function checkOptions(
    value: unknown,
    name: string,
    keys: readonly string[],
): void {
    if (typeof value !== 'object' || value === null)
        throw new TypeError(`${name} must be an object`)
    const unknown = Object.keys(value).find((key) => !keys.includes(key))
    if (unknown !== undefined)
        throw new TypeError(
            `${name} has no option "${unknown}"; it takes ${keys.join(', ')}`,
        )
}

/** The password as readers hash it. No message contains the password. */
function password(value: unknown, name: string): string {
    if (value === undefined) return ''
    function refuse(reason: string): never {
        throw new TypeError(`encryption.${name} ${reason}`)
    }
    if (typeof value !== 'string') return refuse('must be a string')
    const prepared = normalizePassword(value)
    if (prepared === '') return refuse('must not be empty')
    if (forbidden.test(prepared))
        return refuse('contains a character that a password cannot have')
    const letters = Array.from(prepared)
    if (
        letters.some((letter) => rightToLeft.test(letter)) &&
        (letters.some(
            (letter) => leftToRight.test(letter) && !rightToLeft.test(letter),
        ) ||
            !rightToLeft.test(letters[0]!) ||
            !rightToLeft.test(letters.at(-1)!))
    )
        return refuse(
            'must start and end with a right-to-left letter and contain no left-to-right ones, because it has right-to-left letters',
        )
    if (new TextEncoder().encode(prepared).length > MAX_PASSWORD_BYTES)
        return refuse(`must have at most ${MAX_PASSWORD_BYTES} bytes in UTF-8`)
    return prepared
}

/** The bits of the entry `P` (ISO 32000-2, table 22). */
function permissionBits(permissions: PdfPermissions): number {
    const names = [
        'print',
        'copy',
        'modify',
        'annotate',
        'fillForms',
        'assemble',
    ]
    checkOptions(permissions, 'encryption.permissions', names)
    const {
        print = true,
        copy = true,
        modify = true,
        annotate = true,
        fillForms = annotate,
        assemble = modify,
    } = permissions
    for (const [index, value] of [
        print === 'low-resolution' || print,
        copy,
        modify,
        annotate,
        fillForms,
        assemble,
    ].entries()) {
        if (typeof value !== 'boolean')
            throw new TypeError(
                `encryption.permissions.${names[index]} must be true or false${index === 0 ? " or 'low-resolution'" : ''}`,
            )
    }
    if (annotate && !fillForms)
        throw new TypeError(
            'encryption.permissions: fillForms: false needs annotate: false, because whoever may comment may also fill in forms',
        )
    if (modify && !assemble)
        throw new TypeError(
            'encryption.permissions: assemble: false needs modify: false, because whoever may change the content may also change the pages',
        )
    return (
        (print === false ? 0 : 1 << 2) |
        (modify ? 1 << 3 : 0) |
        (copy ? 1 << 4 : 0) |
        (annotate ? 1 << 5 : 0) |
        (fillForms ? 1 << 8 : 0) |
        (assemble ? 1 << 10 : 0) |
        (print === true ? 1 << 11 : 0)
    )
}

/** What the engine needs for `encryption`, which is checked here. */
export function backendEncryption(
    encryption: PdfEncryption | undefined,
): BackendEncryption | undefined {
    if (encryption === undefined) return undefined
    checkOptions(encryption, 'encryption', [
        'userPassword',
        'ownerPassword',
        'permissions',
    ])
    const { permissions = {} } = encryption
    const userPassword = password(encryption.userPassword, 'userPassword')
    const ownerPassword = password(encryption.ownerPassword, 'ownerPassword')
    const bits = permissionBits(permissions)
    if (bits !== permissionBits({})) {
        if (ownerPassword === '')
            throw new TypeError(
                'encryption.permissions needs an ownerPassword: without one, the user password opens the PDF with all permissions',
            )
        if (ownerPassword === userPassword)
            throw new TypeError(
                'encryption.permissions needs an ownerPassword that differs from the userPassword: the owner password opens the PDF with all permissions',
            )
    } else if (userPassword === '') {
        throw new TypeError(
            'encryption protects nothing: set a userPassword, or an ownerPassword with permissions that forbid something',
        )
    }
    return {
        userPassword,
        ownerPassword: ownerPassword || userPassword,
        permissions: bits,
    }
}

/** Refuses the encryption of a document that is to be PDF/A. */
export function checkEncryptable({
    standards = [],
    facturX,
}: Pick<DocumentInput, 'standards' | 'facturX'>): void {
    const standard = standards.find((name) => name.startsWith('pdf-a-'))
    if (facturX === undefined && standard === undefined) return
    throw engineError(
        'STANDARD_VIOLATION',
        facturX === undefined
            ? `PDF/A forbids encryption: render without the standard "${standard}" or without encryption`
            : 'PDF/A forbids encryption, and a ZUGFeRD or Factur-X invoice is a PDF/A-3 file: render it without encryption',
        'standards',
    )
}

/** 32 random bytes, from which the engine takes every key of one file. */
export function encryptionSeed(): Uint8Array {
    return crypto.getRandomValues(new Uint8Array(32))
}

/**
 * `report` without the engine's `done`: the PDF is not done before it is
 * encrypted. The end of the progress reports it then.
 */
export function beforeEncryption(
    report: BackendProgress | undefined,
): BackendProgress | undefined {
    return (
        report &&
        ((stage, page, pages, fraction) => {
            if (fraction < 1) report(stage, page, pages, fraction)
        })
    )
}

/** The result of `rendering` with its PDF encrypted. */
export async function encryptResult(
    rendering: Promise<BackendRenderResult>,
    { encryptPdf }: Pick<Backend, 'encryptPdf'>,
    encryption: BackendEncryption,
    signal: AbortSignal,
): Promise<BackendRenderResult> {
    const result = await rendering
    throwIfAborted(signal)
    return { ...result, pdf: await encryptPdf(result.pdf, encryption, signal) }
}
