import {
    spawn,
    type ChildProcess,
    type ChildProcessByStdio,
} from 'node:child_process'
import { createServer } from 'node:net'
import type { Readable } from 'node:stream'
import { isRecord } from './runtime.ts'

// Child processes of the consumer checks: commands that must succeed,
// commands whose failure is the expected result, and servers that must
// answer before a check runs.

/** Runs a program with inherited output; rejects when it fails. */
export function run(
    program: string,
    args: readonly string[],
    cwd: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    return new Promise((resolveRun, rejectRun) => {
        const child = spawn(program, [...args], { cwd, env, stdio: 'inherit' })
        child.once('error', rejectRun)
        child.once('exit', (code) =>
            code === 0
                ? resolveRun()
                : rejectRun(new Error(`${program} ${args.join(' ')} failed`)),
        )
    })
}

/** Runs a program, shows its output and returns its exit code and output. */
export function runCaptured(
    program: string,
    args: readonly string[],
    cwd: string,
    env: NodeJS.ProcessEnv,
): Promise<{ code: number | null; output: string }> {
    return new Promise((resolveRun, rejectRun) => {
        const child = spawn(program, [...args], {
            cwd,
            env,
            stdio: ['ignore', 'pipe', 'pipe'],
        })
        const output = collectOutput(child)
        child.once('error', rejectRun)
        child.once('close', (code) => resolveRun({ code, output: output() }))
    })
}

/** Shows what a program writes; the function returns it all up to now. */
function collectOutput({
    stdout,
    stderr,
}: ChildProcessByStdio<null, Readable, Readable>): () => string {
    let output = ''
    function collect(chunk: Buffer, stream: NodeJS.WriteStream) {
        output += chunk.toString()
        stream.write(chunk)
    }
    stdout.on('data', (chunk: Buffer) => collect(chunk, process.stdout))
    stderr.on('data', (chunk: Buffer) => collect(chunk, process.stderr))
    return () => output
}

/** A free TCP port on the loopback interface. */
export function freePort(): Promise<number> {
    return new Promise((resolvePort, rejectPort) => {
        const server = createServer()
        server.once('error', rejectPort)
        server.listen(0, '127.0.0.1', () => {
            const address = server.address()
            const port = isRecord(address) ? Number(address.port) : 0
            server.close(() => resolvePort(port))
        })
    })
}

export function delay(ms: number): Promise<void> {
    return new Promise((resolveDelay) => setTimeout(resolveDelay, ms))
}

/** Waits until the server answers any request, or fails after `timeoutMs`. */
export async function waitForServer(
    url: string,
    child: ChildProcess,
    timeoutMs: number,
): Promise<void> {
    const deadline = Date.now() + timeoutMs
    while (Date.now() < deadline) {
        // A server ended by a signal (OOM killer, crash) has no exit code.
        if (child.exitCode !== null || child.signalCode !== null)
            throw new Error(
                `The server exited with ${child.exitCode ?? child.signalCode}`,
            )
        try {
            // eslint-disable-next-line no-await-in-loop -- polls one server until it answers
            await fetch(url, { signal: AbortSignal.timeout(5_000) })
            return
        } catch {
            // eslint-disable-next-line no-await-in-loop -- polls one server until it answers
            await delay(250)
        }
    }
    throw new Error(`No answer from ${url} within ${timeoutMs} ms`)
}

/** Stops a child process and waits until it has exited. */
export function stopProcess(child: ChildProcess): Promise<void> {
    if (child.exitCode !== null || child.signalCode !== null)
        return Promise.resolve()
    return new Promise((resolveStop) => {
        child.once('exit', () => resolveStop())
        child.kill()
    })
}

/**
 * Starts a server program and shows its output, waits up to two minutes
 * until it answers on `port`, runs `check` with its origin and its output so
 * far, and stops it.
 */
export async function withServer(
    program: string,
    args: readonly string[],
    cwd: string,
    env: NodeJS.ProcessEnv,
    port: number,
    check: (origin: string, output: () => string) => Promise<void>,
): Promise<void> {
    const child = spawn(program, [...args], {
        cwd,
        env,
        stdio: ['ignore', 'pipe', 'pipe'],
    })
    const output = collectOutput(child)
    try {
        const origin = `http://127.0.0.1:${port}`
        await waitForServer(`${origin}/`, child, 120_000)
        await check(origin, output)
    } finally {
        await stopProcess(child)
    }
}
