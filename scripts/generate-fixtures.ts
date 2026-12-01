import { mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { corpusDocuments } from '../web/src/tests/corpus/documents.tsx'
import { corpusWire } from '../web/src/tests/corpus/wire.ts'

// Writes the corpus documents (web/src/tests/corpus) as the engine receives
// them to fixtures/documents for the Rust suites: <name>.json with the IR and,
// for documents with images or data tables, <name>.assets.json with their
// files below fixtures/ in asset order; the columnar channel's buffers go to
// fixtures/channel. Removes stale files and formats the result like
// `bun run format`. web/src/tests/corpus/corpus.test.ts fails when the
// committed files drift from the JSX sources.
const root = fileURLToPath(new URL('../', import.meta.url))
const directory = resolve(root, 'fixtures/documents')
const channelDirectory = resolve(root, 'fixtures/channel')
mkdirSync(directory, { recursive: true })
mkdirSync(channelDirectory, { recursive: true })

const wires = await Promise.all(
    corpusDocuments.map(async ({ name, element }) => ({
        name,
        wire: await corpusWire(name, element),
    })),
)
const files = new Map<string, unknown>()
const channelFiles = new Map<string, Uint8Array>()
for (const { name, wire } of wires) {
    files.set(`${name}.json`, wire.ir)
    if (wire.assets.length > 0) files.set(`${name}.assets.json`, wire.assets)
    for (const [path, bytes] of wire.channel) {
        channelFiles.set(path.slice('channel/'.length), bytes)
    }
}
for (const file of readdirSync(channelDirectory)) {
    if (!channelFiles.has(file)) rmSync(resolve(channelDirectory, file))
}
for (const [file, bytes] of channelFiles) {
    writeFileSync(resolve(channelDirectory, file), bytes)
}

for (const file of readdirSync(directory)) {
    if (file.endsWith('.json') && !files.has(file)) {
        rmSync(resolve(directory, file))
    }
}
for (const [file, content] of files) {
    writeFileSync(
        resolve(directory, file),
        `${JSON.stringify(content, null, 4)}\n`,
    )
}

const format = Bun.spawnSync([process.execPath, 'fmt', directory], {
    stdout: 'inherit',
    stderr: 'inherit',
})
if (format.exitCode !== 0) process.exit(format.exitCode)
console.log(`Wrote ${corpusDocuments.length} documents to fixtures/documents`)
