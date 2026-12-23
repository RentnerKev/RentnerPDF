// Few PDFs are protected by a password, so their decryption has a WebAssembly
// module of its own. It turns the file into one that the reader can open.

import { engineError } from '../engine/errors.ts'

interface SecurityExports {
    readonly memory: { readonly buffer: ArrayBuffer }
    rpdf_security_abi_version(): number
    rpdf_security_input(length: number): number
    /** The status of the reader: 2 stands for a wrong password. */
    rpdf_security_decrypt(passwordLength: number): number
    rpdf_security_output(): number
    rpdf_security_output_len(): number
}

declare const WebAssembly: {
    Instance: new (module: object) => { exports: SecurityExports }
}

/**
 * The decrypted PDF, which lies in the memory of an instance of its own, or
 * the status of the failure. Clears the password.
 */
export function decrypt(
    compiled: object,
    pdf: Uint8Array,
    password: Uint8Array,
): Uint8Array | number {
    const { exports } = new WebAssembly.Instance(compiled)
    if (exports.rpdf_security_abi_version?.() !== 1)
        throw new Error(
            'Incompatible RentnerPDF security WebAssembly interface',
        )
    const length = pdf.length + password.length
    const start = exports.rpdf_security_input(length) >>> 0
    if (!start)
        throw engineError('LIMIT_EXCEEDED', 'Cannot allocate PDF viewer input')
    const input = new Uint8Array(exports.memory.buffer, start, length)
    input.set(pdf)
    input.set(password, pdf.length)
    const passwordLength = password.length
    password.fill(0)
    return (
        exports.rpdf_security_decrypt(passwordLength) ||
        new Uint8Array(
            exports.memory.buffer,
            exports.rpdf_security_output() >>> 0,
            exports.rpdf_security_output_len() >>> 0,
        )
    )
}
