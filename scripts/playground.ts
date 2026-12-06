import { parseArgs } from 'node:util'
import { createAppFiles } from '../web/playground/dev/app-files.ts'
import { buildPlayground, defaultOutDir } from './playground/build.ts'
import { createDevEventStream } from './playground/events.ts'
import { servePlayground } from './playground/serve.ts'
import { watchPlayground } from './playground/watch.ts'

// `bun run playground:build` builds the playground (web/playground) into
// web/playground/dist (git-ignored): static files that work below any path.
// `bun run playground:dev` builds it for development, serves it on
// http://127.0.0.1:4173, rebuilds it when the app, the examples, the
// package source or the WebAssembly engine change, and reloads open pages.
//
//   --dev          serve, rebuild on changes and reload the page
//   --port <n>     port of the local server (default 4173, 0 = any)
//   --file <path>  with --dev: preview an app's own document file, rebuilt
//                  when it or one of its imports changes (repeatable)

const { values } = parseArgs({
    options: {
        dev: { type: 'boolean', default: false },
        port: { type: 'string', default: '4173' },
        file: { type: 'string', multiple: true, default: [] },
    },
})

const port = Number(values.port)
if (!Number.isInteger(port) || port < 0 || port > 65_535) {
    throw new Error(`--port must be a port number; got ${values.port}`)
}
if (values.file.length > 0 && !values.dev) {
    throw new Error(
        '--file previews app files on the development server; add --dev',
    )
}

const build = async (): Promise<void> => {
    const started = performance.now()
    const files = await buildPlayground({
        outDir: defaultOutDir,
        dev: values.dev,
    })
    console.log(
        `Built the playground (${files.length} files) in ${Math.round(performance.now() - started)} ms: ${defaultOutDir}`,
    )
}

await build()

if (values.dev) {
    const events = createDevEventStream()
    const appFiles =
        values.file.length === 0
            ? undefined
            : createAppFiles({
                  files: values.file,
                  onChange: (id, version) => {
                      console.log(`Rebuilt the app file ${id}.`)
                      events.send('app-file', { id, version })
                  },
              })
    const server = servePlayground({
        dir: defaultOutDir,
        port,
        dev: { events, ...(appFiles === undefined ? {} : { appFiles }) },
    })
    watchPlayground({
        rebuild: async () => {
            try {
                await build()
                events.send('reload', {})
            } catch (error) {
                const message =
                    error instanceof Error ? error.message : String(error)
                console.error(message)
                events.send('build-failed', { message })
            }
        },
    })
    for (const entry of appFiles?.list() ?? []) {
        console.log(`Previewing the app file ${entry.file} (${entry.id}).`)
    }
    console.log(
        `RentnerPDF playground: http://127.0.0.1:${server.port}/ (rebuilds and reloads on changes; Ctrl+C stops it)`,
    )
}
