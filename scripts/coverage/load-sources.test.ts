// Not part of the test suite: scripts/coverage/typescript.ts runs it on its
// own to get the executable lines of the sources that no test loads.
import { expect, test } from 'bun:test'
import { typeScriptSources } from './sources.ts'

test.each(typeScriptSources())('loads %s', async (file) => {
    const url = new URL(`../../${file}`, import.meta.url)
    expect(await import(url.href)).toBeDefined()
})
