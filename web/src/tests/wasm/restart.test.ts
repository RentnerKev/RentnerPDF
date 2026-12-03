// Fault injection against the local WebAssembly build (`bun run build:wasm`).
// The failing render rejects with INTERNAL, the module is instantiated again
// and every engine of the realm renders as before. In a child process, so
// the reset leaves the engines of the other test files alone.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

describe('WebAssembly backend after a trap', () => {
    test('the module restarts with the fonts and theme of every engine', () => {
        const run = spawnSync(
            process.execPath,
            [fileURLToPath(new URL('./restart.child.ts', import.meta.url))],
            { encoding: 'utf8', timeout: 120_000 },
        )
        expect(run.stderr).toBe('')
        const outcome: unknown = JSON.parse(run.stdout)
        expect(outcome).toEqual({
            // V8 and JavaScriptCore word the trap differently.
            failure: expect.stringMatching(
                /^INTERNAL: the WebAssembly engine stopped: .*unreachable/i,
            ),
            replaced: true,
            afterIsSame: true,
            otherIsSame: true,
            freshIsSame: true,
        })
    })
})
