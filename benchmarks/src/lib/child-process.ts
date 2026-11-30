import { spawn } from 'node:child_process'
import type { Runtime } from '../measure/Types/result.ts'

export interface ChildOutcome {
    readonly code: number | null
    readonly stdout: string
    readonly stderr: string
    /** Wall time from spawn to exit, including runtime startup. */
    readonly wallMs: number
}

const command = (runtime: Runtime, script: string): [string, string[]] =>
    runtime === 'bun'
        ? ['bun', [script]]
        : // --expose-gc lets mitata collect garbage between samples, as Bun.gc does.
          ['node', ['--expose-gc', script]]

export const runChild = (
    runtime: Runtime,
    script: string,
    args: readonly string[],
    cwd: string,
    timeoutMs = 600_000,
): Promise<ChildOutcome> =>
    new Promise((resolve, reject) => {
        const [bin, base] = command(runtime, script)
        const start = performance.now()
        const child = spawn(bin, [...base, ...args], {
            cwd,
            stdio: ['ignore', 'pipe', 'pipe'],
            timeout: timeoutMs,
        })
        let stdout = ''
        let stderr = ''
        child.stdout.setEncoding('utf8').on('data', (chunk: string) => {
            stdout += chunk
        })
        child.stderr.setEncoding('utf8').on('data', (chunk: string) => {
            stderr += chunk
        })
        child.once('error', reject)
        child.once('close', (code) => {
            resolve({ code, stdout, stderr, wallMs: performance.now() - start })
        })
    })
