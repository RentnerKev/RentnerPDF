import type { TranspileResult } from './Types/transpile.ts'

/** Uses the local playground server's Bun transpiler from the browser. */
export async function transpile(
    source: string,
    signal: AbortSignal,
): Promise<TranspileResult> {
    const response = await fetch('/api/transpile', {
        method: 'POST',
        headers: { 'content-type': 'text/plain; charset=utf-8' },
        body: source,
        signal,
    })
    if (!response.ok) {
        throw new Error(
            `The playground server could not transpile the source (HTTP ${response.status}).`,
        )
    }
    return (await response.json()) as TranspileResult
}
