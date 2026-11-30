import { cpSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'

// tsc only emits code. The default font loader reads the bundled Noto Sans
// files relative to itself, so ship them, their license and their sources in
// dist/fonts, next to dist/engine.
const root = fileURLToPath(new URL('../', import.meta.url))
cpSync(resolve(root, 'web/src/fonts'), resolve(root, 'dist/fonts'), {
    recursive: true,
})
