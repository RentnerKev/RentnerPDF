// The `workerd` entry (Cloudflare Workers): the root API, with its own
// createEngine() and a render() that explains why it has no default engine.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { document, page, render as rootRender, text } from '../index.ts'
import * as workerd from '../workerd.ts'
import { settle } from './settle.ts'

describe('workerd entry', () => {
    test('createEngine() instantiates the bundled module again after a failure', () => {
        const run = spawnSync(
            process.execPath,
            [fileURLToPath(new URL('./workerd.child.ts', import.meta.url))],
            { encoding: 'utf8', timeout: 120_000 },
        )
        expect(run.stderr).toBe('')
        expect(JSON.parse(run.stdout)).toEqual({
            first: 'passing failure',
            backend: 'wasm',
            rendered: true,
            fetches: 2,
        })
    })

    test('render() rejects with a TypeError that points to createEngine()', async () => {
        // The root render() would try to read the bundled fonts, which a
        // Worker cannot.
        expect(workerd.render).not.toBe(rootRender)
        const error = await settle(
            workerd.render(document({}, [page({}, [text('Hello')])])),
        )
        expect(error).toBeInstanceOf(TypeError)
        expect(error).toMatchObject({
            message: expect.stringContaining(
                'createEngine({ fonts, defaultFont: false })',
            ),
        })
    })
})
