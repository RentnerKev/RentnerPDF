import { type ChildProcess, spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { totalmem } from 'node:os'
import type { Runtime } from '../measure/Types/result.types.ts'

export interface ChildOutcome {
    readonly code: number | null
    readonly stdout: string
    readonly stderr: string
    /** Wall time from spawn to exit, including runtime startup. */
    readonly wallMs: number
    /** The signal that ended the child: the timeout, or the OS on out-of-memory. */
    readonly signal: NodeJS.Signals | null
    /** Set when the harness stopped the child at its memory limit. */
    readonly memoryLimitBytes?: number
}

/** The last `lines` lines of a child's stderr, joined into one line. */
export function stderrTail(stderr: string, lines: number): string {
    return stderr.trim().split(/\r?\n/).slice(-lines).join(' ')
}

/**
 * A child may use three quarters of the machine's memory. A library that
 * runs out of memory on a large document (S11) is stopped there and
 * reported, instead of taking the runner and every other result with it.
 */
function childMemoryLimitBytes(): number {
    return Math.floor(totalmem() * 0.75)
}

/** Resident memory of a process from `/proc` (Linux); `undefined` elsewhere. */
export function residentBytes(pid: number): number | undefined {
    try {
        const status = readFileSync(`/proc/${pid}/status`, 'utf8')
        const kib = /^VmRSS:\s+(\d+) kB$/m.exec(status)?.[1]
        return kib === undefined ? undefined : Number(kib) * 1024
    } catch {
        return undefined
    }
}

/** Kills `child` once its resident memory passes `limitBytes`. */
function watchMemory(
    child: ChildProcess,
    limitBytes: number,
    onLimit: () => void,
): () => void {
    const timer = setInterval(() => {
        const pid = child.pid
        const rss = pid === undefined ? undefined : residentBytes(pid)
        if (rss === undefined || rss <= limitBytes) return
        clearInterval(timer)
        onLimit()
        child.kill('SIGKILL')
    }, 1_000)
    return () => clearInterval(timer)
}

function command(runtime: Runtime, script: string): [string, string[]] {
    return runtime === 'bun'
        ? ['bun', [script]]
        : // --expose-gc lets mitata collect garbage between samples, as Bun.gc does.
          ['node', ['--expose-gc', script]]
}

export function runChild(
    runtime: Runtime,
    script: string,
    args: readonly string[],
    cwd: string,
    timeoutMs = 600_000,
): Promise<ChildOutcome> {
    return new Promise((resolve, reject) => {
        const [bin, base] = command(runtime, script)
        const start = performance.now()
        const child = spawn(bin, [...base, ...args], {
            cwd,
            stdio: ['ignore', 'pipe', 'pipe'],
            timeout: timeoutMs,
        })
        let stdout = ''
        let stderr = ''
        let stopped = false
        const limitBytes = childMemoryLimitBytes()
        const unwatch = watchMemory(child, limitBytes, () => {
            stopped = true
        })
        child.stdout.setEncoding('utf8').on('data', (chunk: string) => {
            stdout += chunk
        })
        child.stderr.setEncoding('utf8').on('data', (chunk: string) => {
            stderr += chunk
        })
        child.once('error', (error) => {
            unwatch()
            reject(error)
        })
        child.once('close', (code, signal) => {
            unwatch()
            resolve({
                code,
                stdout,
                stderr,
                wallMs: performance.now() - start,
                signal,
                ...(stopped ? { memoryLimitBytes: limitBytes } : {}),
            })
        })
    })
}

/** A long-running child (the S13 server) and its first `READY <port>` line. */
interface ServerChild {
    readonly process: ChildProcess
    /** The port from the child's `READY <port>` line. */
    readonly ready: Promise<number>
    /** Everything the child wrote to stderr so far. */
    stderr(): string
    /** Stops the child and waits for it to exit. */
    stop(): Promise<void>
}

export function startServerChild(
    runtime: Runtime,
    script: string,
    args: readonly string[],
    cwd: string,
    readyTimeoutMs = 120_000,
): ServerChild {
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
            // Only a complete line: a chunk may end inside the port.
            const match = /^READY (\d+)\r?\n/m.exec(stdout)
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
                    stderrTail(stderr, 3) || `server exited with code ${code}`,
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
