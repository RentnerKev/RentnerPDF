import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { type ChildOutcome, stderrTail } from '../lib/child-process.ts'

/** The harness package (`benchmarks/`), the working directory of children. */
export const harnessRoot = fileURLToPath(new URL('../..', import.meta.url))
export const resultsDir = join(harnessRoot, 'results')
/** PDFs that pass through the correctness gate. */
export const outDir = join(resultsDir, 'out')

function script(name: string): string {
    return fileURLToPath(new URL(`../measure/${name}`, import.meta.url))
}

export const childScripts = {
    document: script('child.ts'),
    mass: script('mass.ts'),
    concurrency: script('concurrency.ts'),
    server: script('server.ts'),
} as const

/**
 * Child timeout: one render of a large document takes minutes in the
 * slowest library (React-PDF on the S4 table). S11 sets its own limit
 * (`timeLimitMs`); there the WebAssembly engine on Node.js takes about 25
 * to 40 seconds per render on CI.
 */
export function childTimeoutMs(large: boolean): number {
    return large ? 7_200_000 : 3_600_000
}

/**
 * Why a child failed: the memory limit, the time limit (`timeoutMs`, when
 * the child ran that long), the last stderr lines, the signal or the exit
 * code.
 */
export function failure(outcome: ChildOutcome, timeoutMs?: number): string {
    const stderr = stderrTail(outcome.stderr, 3)
    if (outcome.memoryLimitBytes !== undefined) {
        const gib = (outcome.memoryLimitBytes / 1024 ** 3).toFixed(1)
        const minutes = (outcome.wallMs / 60_000).toFixed(0)
        return `stopped after ${minutes} min at the harness's memory limit (${gib} GiB RSS, three quarters of the machine)`
    }
    if (
        outcome.signal !== null &&
        timeoutMs !== undefined &&
        outcome.wallMs >= timeoutMs
    ) {
        return `did not finish within ${(timeoutMs / 60_000).toFixed(0)} min (the time limit per library and runtime)`
    }
    if (outcome.signal !== null) {
        const minutes = (outcome.wallMs / 60_000).toFixed(0)
        const killed = `killed by ${outcome.signal} after ${minutes} min (timeout or out of memory)`
        return stderr ? `${killed}: ${stderr}` : killed
    }
    return stderr || `exit code ${outcome.code}`
}
