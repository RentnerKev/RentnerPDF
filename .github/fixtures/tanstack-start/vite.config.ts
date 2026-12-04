import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

// The consumer check sets RENTNERPDF_NATIVE_TARGET to the host's napi-rs
// target (for a deployment: the server's, such as linux-x64-gnu). The
// output then keeps that native binding and the WebAssembly engine and
// leaves out the other five; unset, it keeps all six.
const target = process.env.RENTNERPDF_NATIVE_TARGET
const otherBindings =
    target === undefined
        ? undefined
        : new RegExp(
              String.raw`@rentnerkev[\\/]pdf[\\/]dist[\\/]native[\\/]rentnerpdf\.(?!${target}\.node$)[\w-]+\.node$`,
          )

// The deployment preset comes from NITRO_PRESET (node-server, bun, …).
export default defineConfig({
    plugins: [
        rentnerPdf(),
        tailwindcss(),
        tanstackStart(),
        nitro(
            otherBindings === undefined
                ? {}
                : {
                      traceOpts: {
                          nft: { ignore: (path) => otherBindings.test(path) },
                      },
                  },
        ),
        viteReact(),
    ],
})
