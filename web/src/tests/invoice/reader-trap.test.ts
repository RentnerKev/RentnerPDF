// A trap of the invoice reader: no caller uses the trapped instance again,
// not even one that took its engine before, and the newer one stays.
// In a child process, as its fake module replaces the bundled one.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

describe('the invoice reader after a trap', () => {
    test('loads a new instance on every path and keeps it', () => {
        const run = spawnSync(
            process.execPath,
            [fileURLToPath(new URL('./reader-trap.child.ts', import.meta.url))],
            { encoding: 'utf8', timeout: 60_000 },
        )
        expect(run.stderr).toBe('')
        expect(JSON.parse(run.stdout)).toEqual({
            before: { instance: 1 },
            trap: 'RuntimeError',
            readyAfterTrap: true,
            sync: { instance: 2 },
            syncStays: true,
            second: { instance: 3 },
            again: 'RuntimeError: unreachable',
            keepsSecond: true,
            after: { instance: 3 },
        })
    })
})
