import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [
        // Keeps the engine on the server and out of the pages, and serves the
        // files of the WebAssembly engine to the worker of /editor/local.
        rentnerPdf(),
        tailwindcss(),
        tanstackStart(),
        nitro(),
        viteReact(),
    ],
})
