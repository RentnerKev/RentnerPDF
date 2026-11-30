import { copyFileSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'

// The generated napi-rs loader is plain JavaScript, so tsc does not emit it.
// Copy it next to the compiled entry point; native binaries ship in the
// platform packages and are resolved by the loader at runtime.
const root = fileURLToPath(new URL('../', import.meta.url))
const source = resolve(root, 'web/src/native')
const target = resolve(root, 'dist/native')
mkdirSync(target, { recursive: true })
for (const file of ['binding.generated.js', 'binding.generated.d.ts'])
    copyFileSync(resolve(source, file), resolve(target, file))
