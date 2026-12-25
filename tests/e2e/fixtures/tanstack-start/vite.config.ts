import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

// The deployment preset comes from NITRO_PRESET (node-server, bun, …).
export default defineConfig({
    plugins: [
        rentnerPdf(),
        tailwindcss(),
        tanstackStart(),
        nitro(),
        viteReact(),
    ],
})
