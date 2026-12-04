import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

// The deployment preset comes from NITRO_PRESET (node-server, bun, …).
// `client: 'allow'` lets the outline page import from the package root;
// the consumer check still rejects any engine code or file in the client
// output.
export default defineConfig({
    plugins: [
        rentnerPdf({ client: 'allow' }),
        tailwindcss(),
        tanstackStart(),
        nitro(),
        viteReact(),
    ],
})
