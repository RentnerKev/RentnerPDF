import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { snippetDocuments, syncSnippets } from './docs/snippets.ts'

// Copies the snippet files' code into the marked code blocks of the guides
// (`snippetDocuments`: the README, the usage guide, the migration guides
// and the Next.js, TanStack Start, ZUGFeRD, Node.js and Cloudflare Workers
// recipes). `--check` only reports guides that are out of date;
// web/src/tests/docs runs the same check in `bun test`.

const root = fileURLToPath(new URL('../', import.meta.url))
const check = process.argv.includes('--check')
function read(file: string): string {
    return readFileSync(resolve(root, file), 'utf8').replaceAll('\r\n', '\n')
}

let failed = false
for (const document of snippetDocuments) {
    const markdown = read(document)
    const result = syncSnippets(markdown, read)
    for (const problem of result.problems) {
        console.error(`${document}:${problem.line}: ${problem.message}`)
        failed = true
    }
    if (result.markdown === markdown) continue
    if (check) {
        console.error(`${document} is out of date: run bun run docs:snippets`)
        failed = true
    } else {
        writeFileSync(resolve(root, document), result.markdown)
        console.log(`updated ${document}`)
    }
}
if (failed) process.exitCode = 1
