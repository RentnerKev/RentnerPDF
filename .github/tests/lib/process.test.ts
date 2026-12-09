import { expect, test } from 'bun:test'
import { spawn } from 'node:child_process'
import { freePort, waitForServer } from '../../scripts/lib/process.ts'

test('waitForServer stops at once when a signal ends the server', async () => {
    const child = spawn(
        process.execPath,
        ['-e', 'setInterval(() => {}, 1000)'],
        {
            stdio: 'ignore',
        },
    )
    await new Promise((resolveSpawn) => child.once('spawn', resolveSpawn))
    const exited = new Promise((resolveExit) => child.once('exit', resolveExit))
    child.kill('SIGKILL')
    await exited
    expect(child.exitCode).toBeNull()
    expect(child.signalCode).toBe('SIGKILL')
    const port = await freePort()
    const started = Date.now()
    await expect(
        waitForServer(`http://127.0.0.1:${port}/`, child, 3_000),
    ).rejects.toThrow('The server exited with SIGKILL')
    expect(Date.now() - started).toBeLessThan(2_000)
})

test('waitForServer still reports an exit code', async () => {
    const child = spawn(process.execPath, ['-e', 'process.exit(3)'], {
        stdio: 'ignore',
    })
    await new Promise((resolveExit) => child.once('exit', resolveExit))
    const port = await freePort()
    await expect(
        waitForServer(`http://127.0.0.1:${port}/`, child, 3_000),
    ).rejects.toThrow('The server exited with 3')
})
