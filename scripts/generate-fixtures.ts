import { mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { renderToIr } from '../web/src/jsx/evaluate.ts'
import { corpusDocuments } from '../web/src/tests/corpus/documents.tsx'

// Writes the IR of the corpus documents (web/src/tests/corpus) to
// fixtures/documents/<name>.json for the Rust suites, removes stale files and
// formats the result like `bun run format`. web/src/tests/corpus/corpus.test.ts
// fails when the committed files drift from the JSX sources.
const root = fileURLToPath(new URL('../', import.meta.url))
const directory = resolve(root, 'fixtures/documents')
mkdirSync(directory, { recursive: true })

const names = new Set(corpusDocuments.map(({ name }) => `${name}.json`))
for (const file of readdirSync(directory)) {
    if (file.endsWith('.json') && !names.has(file)) {
        rmSync(resolve(directory, file))
    }
}
await Promise.all(
    corpusDocuments.map(async ({ name, element }) => {
        const ir = await renderToIr(element)
        writeFileSync(
            resolve(directory, `${name}.json`),
            `${JSON.stringify(ir, null, 4)}\n`,
        )
    }),
)

const format = Bun.spawnSync([process.execPath, 'fmt', directory], {
    stdout: 'inherit',
    stderr: 'inherit',
})
if (format.exitCode !== 0) process.exit(format.exitCode)
console.log(`Wrote ${corpusDocuments.length} documents to fixtures/documents`)
