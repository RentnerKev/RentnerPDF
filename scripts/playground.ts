import { parseArgs } from 'node:util'
import { buildPlayground, defaultOutDir } from './playground/build.ts'
import { servePlayground } from './playground/serve.ts'
import { watchPlayground } from './playground/watch.ts'

// `bun run playground:build` builds the playground (web/playground) into
// web/playground/dist (git-ignored). `bun run playground:dev` builds it,
// serves it on http://127.0.0.1:4173 and rebuilds it when the app, the
// examples, the package source or the WebAssembly engine change. It runs
// locally only: the editor's TSX is transpiled by this server.
//
//   --dev          serve and rebuild on changes
//   --port <n>     port of the local server (default 4173, 0 = any)

const { values } = parseArgs({
    options: {
        dev: { type: 'boolean', default: false },
        port: { type: 'string', default: '4173' },
    },
})

const port = Number(values.port)
if (!Number.isInteger(port) || port < 0 || port > 65_535) {
    throw new Error(`--port must be a port number; got ${values.port}`)
}

const build = async (): Promise<void> => {
    const started = performance.now()
    const files = await buildPlayground({ outDir: defaultOutDir })
    console.log(
        `Built the playground (${files.length} files) in ${Math.round(performance.now() - started)} ms: ${defaultOutDir}`,
    )
}

await build()

if (values.dev) {
    const server = servePlayground({ dir: defaultOutDir, port })
    watchPlayground({
        rebuild: async () => {
            try {
                await build()
                console.log('Reload the page to see the changes.')
            } catch (error) {
                console.error(error instanceof Error ? error.message : error)
            }
        },
    })
    console.log(
        `RentnerPDF playground: http://127.0.0.1:${server.port}/ (rebuilds on changes; Ctrl+C stops it)`,
    )
}
