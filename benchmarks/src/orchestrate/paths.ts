import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

/** The harness package (`benchmarks/`), the working directory of children. */
export const harnessRoot = fileURLToPath(new URL('../..', import.meta.url))
export const resultsDir = join(harnessRoot, 'results')
/** PDFs that pass through the correctness gate. */
export const outDir = join(resultsDir, 'out')

const script = (name: string): string =>
    fileURLToPath(new URL(`../measure/${name}`, import.meta.url))

export const childScripts = {
    document: script('child.ts'),
    mass: script('mass.ts'),
    concurrency: script('concurrency.ts'),
    server: script('server.ts'),
} as const

/** The last three stderr lines of a failed child, or its exit code. */
export const failure = (stderr: string, code: number | null): string =>
    stderr.trim().split(/\r?\n/).slice(-3).join(' ') || `exit code ${code}`
