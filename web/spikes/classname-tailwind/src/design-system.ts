/**
 * Loads Tailwind's design system for a CSS entry, the same API Tailwind CSS
 * IntelliSense uses for v4 projects (`__unstable__loadDesignSystem`).
 */
import { dirname, resolve } from 'node:path'
import { __unstable__loadDesignSystem } from 'tailwindcss'

const spikeRoot = resolve(import.meta.dir, '..')

/** Editor entry for a Bun-only project: Tailwind plus the RentnerPDF file. */
export const editorEntryCss = `@import 'tailwindcss';\n@import './tailwind.css';\n`

async function loadStylesheet(id: string, base: string) {
    const target = id === 'tailwindcss' ? 'tailwindcss/index.css' : id
    const path = target.startsWith('.')
        ? resolve(base, target)
        : Bun.resolveSync(target, base)
    return { path, base: dirname(path), content: await Bun.file(path).text() }
}

export function loadDesignSystem(css = editorEntryCss, base = spikeRoot) {
    return __unstable__loadDesignSystem(css, { base, loadStylesheet })
}
