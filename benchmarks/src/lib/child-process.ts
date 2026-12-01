import { type ChildProcess, spawn } from 'node:child_process'
import type { Runtime } from '../measure/Types/result.ts'

export interface ChildOutcome {
    readonly code: number | null
    readonly stdout: string
    readonly stderr: string
    /** Wall time from spawn to exit, including runtime startup. */
    readonly wallMs: number
    /** The signal that ended the child: the timeout, or the OS on out-of-memory. */
    readonly signal: NodeJS.Signals | null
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
        child.once('close', (code, signal) => {
            resolve({
                code,
                stdout,
                stderr,
                wallMs: performance.now() - start,
                signal,
            })
        })
    })

/** A long-running child (the S13 server) and its first `READY <port>` line. */
export interface ServerChild {
    readonly process: ChildProcess
    /** The port from the child's `READY <port>` line. */
    readonly ready: Promise<number>
    /** Everything the child wrote to stderr so far. */
    stderr(): string
    /** Stops the child and waits for it to exit. */
    stop(): Promise<void>
}

export const startServerChild = (
    runtime: Runtime,
    script: string,
    args: readonly string[],
    cwd: string,
    readyTimeoutMs = 120_000,
): ServerChild => {
    const [bin, base] = command(runtime, script)
    const child = spawn(bin, [...base, ...args], {
        cwd,
        stdio: ['ignore', 'pipe', 'pipe'],
    })
    let stdout = ''
    let stderr = ''
    child.stderr.setEncoding('utf8').on('data', (chunk: string) => {
        stderr += chunk
    })
    const exited = new Promise<void>((resolve) => {
        child.once('close', () => resolve())
    })
    const ready = new Promise<number>((resolve, reject) => {
        const timer = setTimeout(() => {
            reject(new Error('server did not report READY in time'))
        }, readyTimeoutMs)
        child.stdout.setEncoding('utf8').on('data', (chunk: string) => {
            stdout += chunk
            const match = /^READY (\d+)$/m.exec(stdout)
            if (match?.[1] !== undefined) {
                clearTimeout(timer)
                resolve(Number(match[1]))
            }
        })
        child.once('error', reject)
        child.once('close', (code) => {
            clearTimeout(timer)
            reject(
                new Error(
                    stderr.trim().split(/\r?\n/).slice(-3).join(' ') ||
                        `server exited with code ${code}`,
                ),
            )
        })
    })
    return {
        process: child,
        ready,
        stderr: () => stderr,
        stop: async () => {
            if (child.exitCode === null && child.signalCode === null) {
                child.kill()
            }
            await exited
        },
    }
}
