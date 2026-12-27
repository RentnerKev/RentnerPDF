import { readdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { rentnerPdf } from '@rentnerkev/pdf/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

const root = dirname(fileURLToPath(import.meta.url))

// Every HTML file in the root is a page: the React preview, the worker
// checks, and the pages the consumer check adds to test the client guard.
const pages = Object.fromEntries(
    readdirSync(root)
        .filter((name) => name.endsWith('.html'))
        .map((name) => [name.slice(0, -'.html'.length), join(root, name)]),
)

export default defineConfig({
    plugins: [rentnerPdf(), react()],
    build: { rollupOptions: { input: pages } },
})
