import { mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { corpusDocuments } from '../web/src/tests/corpus/documents.tsx'
import { corpusWire } from '../web/src/tests/corpus/wire.ts'
import {
    xmlInvoiceViewDocument,
    xmlInvoiceViews,
} from '../web/src/tests/invoice/xml-invoice-views.ts'

// Writes the corpus documents (web/src/tests/corpus) as the engine receives
// them to fixtures/documents for the Rust suites: <name>.json with the IR and,
// for documents with images or data tables, <name>.assets.json with their
// files below fixtures/ in asset order; the columnar channel's buffers and
// the drawings of QR codes go to fixtures/channel. Removes stale files and formats the result like
// `bun run format`. web/src/tests/corpus/corpus.test.ts fails when the
// committed files drift from the JSX sources. The PDF views of invoice XML
// (web/src/tests/invoice/xml-invoice-views.ts) go to fixtures/invoice-views
// the same way, for the visual suite.
const root = fileURLToPath(new URL('../', import.meta.url))
const directory = resolve(root, 'fixtures/documents')
const viewDirectory = resolve(root, 'fixtures/invoice-views')
const channelDirectory = resolve(root, 'fixtures/channel')
mkdirSync(directory, { recursive: true })
mkdirSync(viewDirectory, { recursive: true })
mkdirSync(channelDirectory, { recursive: true })

const wires = await Promise.all(
    corpusDocuments.map(async ({ name, element }) => ({
        name,
        wire: await corpusWire(name, element),
    })),
)
const viewWires = await Promise.all(
    xmlInvoiceViews.map(async (view) => ({
        name: view.name,
        wire: await corpusWire(view.name, await xmlInvoiceViewDocument(view)),
    })),
)
const files = new Map<string, unknown>()
const viewFiles = new Map<string, unknown>()
const channelFiles = new Map<string, Uint8Array>()
for (const [target, list] of [
    [files, wires],
    [viewFiles, viewWires],
] as const) {
    for (const { name, wire } of list) {
        target.set(`${name}.json`, wire.ir)
        if (wire.assets.length > 0)
            target.set(`${name}.assets.json`, wire.assets)
        for (const [path, bytes] of wire.channel) {
            channelFiles.set(path.slice('channel/'.length), bytes)
        }
    }
}
for (const file of readdirSync(channelDirectory)) {
    if (!channelFiles.has(file)) rmSync(resolve(channelDirectory, file))
}
for (const [file, bytes] of channelFiles) {
    writeFileSync(resolve(channelDirectory, file), bytes)
}

for (const [target, list] of [
    [directory, files],
    [viewDirectory, viewFiles],
] as const) {
    for (const file of readdirSync(target)) {
        if (file.endsWith('.json') && !list.has(file)) {
            rmSync(resolve(target, file))
        }
    }
    for (const [file, content] of list) {
        writeFileSync(
            resolve(target, file),
            `${JSON.stringify(content, null, 4)}\n`,
        )
    }
}

const format = Bun.spawnSync(
    [process.execPath, 'fmt', directory, viewDirectory],
    {
        stdout: 'inherit',
        stderr: 'inherit',
    },
)
if (format.exitCode !== 0) process.exit(format.exitCode)
console.log(
    `Wrote ${corpusDocuments.length} documents to fixtures/documents and ${xmlInvoiceViews.length} to fixtures/invoice-views`,
)
