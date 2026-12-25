import { readdirSync, readFileSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, extname, join } from 'node:path'
import type { Connect, Plugin } from 'vite'

// The worker engine loads the WebAssembly engine and the default fonts at
// run time from its `assetBaseUrl`. Vite does not copy them, so this plugin
// serves them from the installed package under /rentnerpdf/: from
// node_modules in `vite dev`, and as files of the client build. They always
// match the installed version.

const contentTypes: Readonly<Record<string, string>> = {
    '.js': 'text/javascript',
    '.wasm': 'application/wasm',
    '.ttf': 'font/ttf',
}

/** The engine files of the installed package, by their path under /rentnerpdf/. */
function engineFiles(root: string): Map<string, string> {
    const manifest = createRequire(join(root, 'package.json')).resolve(
        '@rentnerkev/pdf/package.json',
    )
    const dist = join(dirname(manifest), 'dist')
    const files = new Map<string, string>()
    function add(folder: string, name: string) {
        files.set(`${folder}/${name}`, join(dist, folder, name))
    }
    // The viewer's files in wasm/pkg are part of the bundle already.
    for (const name of readdirSync(join(dist, 'wasm/pkg')))
        if (name.startsWith('rentnerpdf_wasm')) add('wasm/pkg', name)
    for (const name of readdirSync(join(dist, 'fonts'))) add('fonts', name)
    return files
}

/** Answers `vite dev` requests for the files; others pass on. */
function serveFiles(
    files: ReadonlyMap<string, string>,
): Connect.NextHandleFunction {
    return (request, response, next) => {
        // Mounted on /rentnerpdf/, so the URL is the file's path.
        const file = files.get(request.url?.slice(1).split('?')[0] ?? '')
        if (file === undefined) return next()
        const type = contentTypes[extname(file)] ?? 'application/octet-stream'
        response.setHeader('content-type', type)
        readFile(file).then((bytes) => response.end(bytes), next)
    }
}

export function rentnerPdfAssets(): Plugin {
    let files = new Map<string, string>()
    return {
        name: 'rentnerpdf-assets',
        configResolved(config) {
            files = engineFiles(config.root)
        },
        configureServer(server) {
            server.middlewares.use('/rentnerpdf/', serveFiles(files))
        },
        generateBundle() {
            if (this.environment.config.consumer !== 'client') return
            for (const [path, file] of files)
                this.emitFile({
                    type: 'asset',
                    fileName: `rentnerpdf/${path}`,
                    source: readFileSync(file),
                })
        },
    }
}
