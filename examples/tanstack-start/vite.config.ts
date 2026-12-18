import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'
import { rentnerPdfAssets } from './rentnerpdf-assets.ts'

export default defineConfig({
    plugins: [
        // Keeps the engine on the server and out of the pages.
        rentnerPdf(),
        // The files of the WebAssembly engine for /editor/local.
        rentnerPdfAssets(),
        tailwindcss(),
        tanstackStart(),
        nitro(),
        viteReact(),
    ],
})
