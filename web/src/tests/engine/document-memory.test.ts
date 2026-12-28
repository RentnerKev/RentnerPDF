import { expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const child = fileURLToPath(
    new URL('./document-memory.child.ts', import.meta.url),
)

// In Node.js, because Bun's garbage collector also keeps what an old value on
// the stack seems to point to: there, about every second document stays.
test('a render does not keep its input and document in memory', () => {
    const { status, stdout, stderr } = spawnSync(
        'node',
        ['--expose-gc', '--experimental-strip-types', child],
        { encoding: 'utf8', timeout: 60_000 },
    )
    expect(status, stderr).toBe(0)
    expect(JSON.parse(stdout)).toEqual({
        render: true,
        signal: true,
        onWarning: true,
        renderDetailed: true,
        renderPreview: true,
        afterUnknownProperty: true,
    })
}, 60_000)
