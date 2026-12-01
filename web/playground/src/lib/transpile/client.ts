import type { TranspileResult } from './Types/transpile.ts'

/**
 * Turns the editor's TSX into an ES module on the local playground server
 * (Bun's transpiler; the browser has none).
 */
export async function transpile(source: string): Promise<TranspileResult> {
    const response = await fetch('/api/transpile', {
        method: 'POST',
        headers: { 'content-type': 'text/plain; charset=utf-8' },
        body: source,
    })
    if (!response.ok) {
        throw new Error(
            `The playground server could not transpile the source (HTTP ${response.status}).`,
        )
    }
    return (await response.json()) as TranspileResult
}
