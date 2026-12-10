import { describe, expect, test } from 'bun:test'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { startServerChild } from '../../lib/child-process.ts'

describe('server child', () => {
    test('reads the port only from a complete READY line', async () => {
        const directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-server-'))
        try {
            const script = join(directory, 'server.mjs')
            // The READY line arrives in two chunks, split inside the port.
            await writeFile(
                script,
                [
                    "process.stdout.write('READY 41')",
                    "setTimeout(() => process.stdout.write('234\\n'), 200)",
                    'setInterval(() => {}, 1_000)',
                ].join('\n'),
            )
            const child = startServerChild('bun', script, [], directory, 10_000)
            try {
                expect(await child.ready).toBe(41_234)
            } finally {
                await child.stop()
            }
        } finally {
            await rm(directory, { recursive: true, force: true })
        }
    })
})
