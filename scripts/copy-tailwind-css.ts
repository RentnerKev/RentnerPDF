import { copyFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

// `@rentnerkev/pdf/tailwind.css` is the file the engine compiles into its
// built-in theme (core/crates/rentnerpdf/assets/theme); ship the same bytes
// in dist for editors, Tailwind builds and themeFromCssFile().
const root = fileURLToPath(new URL('../', import.meta.url))
copyFileSync(
    resolve(root, 'core/crates/rentnerpdf/assets/theme/tailwind.css'),
    resolve(root, 'dist/tailwind.css'),
)
