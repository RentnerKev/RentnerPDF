import { readdirSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { rentnerPdf } from '@rentnerkev/pdf/vite'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

const root = dirname(fileURLToPath(import.meta.url))

/**
 * Copies the files the render worker loads at runtime into the build:
 * the WebAssembly engine (`dist/wasm/pkg`) and the default fonts
 * (`dist/fonts`) of the installed package, under `rentnerpdf/`, so they
 * always match its version. The engines take `assetBaseUrl: '/rentnerpdf/'`.
 */
function rentnerPdfAssets(): Plugin {
    const dist = join(
        dirname(
            createRequire(import.meta.url).resolve(
                '@rentnerkev/pdf/package.json',
            ),
        ),
        'dist',
    )
    return {
        name: 'rentnerpdf-assets',
        apply: 'build',
        generateBundle() {
            for (const folder of ['wasm/pkg', 'fonts']) {
                for (const name of readdirSync(join(dist, folder))) {
                    if (name.endsWith('.d.ts')) continue
                    this.emitFile({
                        type: 'asset',
                        fileName: `rentnerpdf/${folder}/${name}`,
                        source: readFileSync(join(dist, folder, name)),
                    })
                }
            }
        },
    }
}

// Every HTML file in the root is a page: the React preview, the worker
// checks, and the pages the consumer check adds to test the client guard.
const pages = Object.fromEntries(
    readdirSync(root)
        .filter((name) => name.endsWith('.html'))
        .map((name) => [name.slice(0, -'.html'.length), join(root, name)]),
)

export default defineConfig({
    plugins: [rentnerPdf(), react(), rentnerPdfAssets()],
    build: { rollupOptions: { input: pages } },
})
