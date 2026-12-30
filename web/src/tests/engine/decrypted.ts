import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { decrypt } from '../../viewer/security-module.ts'
import { pdfText } from '../fixtures.ts'

const compiled = new WebAssembly.Module(
    readFileSync(
        fileURLToPath(
            new URL(
                '../../wasm/pkg/rentnerpdf_viewer_security.wasm',
                import.meta.url,
            ),
        ),
    ),
)

/**
 * The decrypted file as text, read by the viewer with exactly this password,
 * or undefined for a wrong one.
 */
export function decrypted(
    pdf: Uint8Array,
    password: string,
): string | undefined {
    const result = decrypt(compiled, pdf, new TextEncoder().encode(password))
    if (result === 2) return undefined
    if (typeof result === 'number') throw new Error(`status ${result}`)
    return pdfText(result)
}

/** The entry `P` of an encrypted PDF. */
export function permissionEntry(pdf: Uint8Array): number {
    return Number(/\/P (-?\d+)/.exec(pdfText(pdf))?.[1])
}
