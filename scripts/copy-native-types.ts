import { copyFileSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'

// tsc does not emit hand-maintained declaration files. The compiled loader
// references the generated binding declarations, so ship them next to it.
// Native binaries ship in the platform packages and are resolved at runtime.
const root = fileURLToPath(new URL('../', import.meta.url))
const target = resolve(root, 'dist/native')
mkdirSync(target, { recursive: true })
copyFileSync(
    resolve(root, 'web/src/native/binding.generated.d.ts'),
    resolve(target, 'binding.generated.d.ts'),
)
