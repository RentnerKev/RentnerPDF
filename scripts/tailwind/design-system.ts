// Tailwind's design system for an editor entry with RentnerPDF's
// tailwind.css: the same API Tailwind CSS IntelliSense uses for v4 projects.
// `__unstable__loadDesignSystem` is an internal Tailwind API, so it is only
// used by tooling and tests, never at runtime.
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { __unstable__loadDesignSystem } from 'tailwindcss'
import type {
    DesignSystem,
    LoadDesignSystem,
    LoadedStylesheet,
} from './Types/design-system.ts'

const root = fileURLToPath(new URL('../../', import.meta.url))
const require = createRequire(import.meta.url)

/** `@rentnerkev/pdf/tailwind.css` as the engine embeds it. */
export const tailwindCssPath = resolve(
    root,
    'core/crates/rentnerpdf/assets/theme/tailwind.css',
)

/** Tailwind's `theme.css` as the engine embeds it. */
export const embeddedThemePath = resolve(
    root,
    'core/crates/rentnerpdf/assets/theme/tailwind-theme.css',
)

/** The editor entry of a project without a web frontend. */
export const editorEntryCss = `@import 'tailwindcss';\n@import '${tailwindCssPath.replaceAll('\\', '/')}';\n`

const loadStylesheet = async (
    id: string,
    base: string,
): Promise<LoadedStylesheet> => {
    const target = id === 'tailwindcss' ? 'tailwindcss/index.css' : id
    const path =
        target.startsWith('.') || /^(?:[a-zA-Z]:)?\//.test(target)
            ? resolve(base, target)
            : require.resolve(target, { paths: [base] })
    return { path, base: dirname(path), content: await readFile(path, 'utf8') }
}

const load = __unstable__loadDesignSystem as unknown as LoadDesignSystem

/** Loads the design system Tailwind CSS IntelliSense would see for `css`. */
export const loadDesignSystem = (
    css = editorEntryCss,
    base = root,
): Promise<DesignSystem> => load(css, { base, loadStylesheet })

/**
 * Every class IntelliSense suggests, sorted and without duplicates; from
 * `designSystem` or the default editor entry's.
 */
export const tailwindClassList = async (
    designSystem?: DesignSystem,
): Promise<string[]> => {
    designSystem ??= await loadDesignSystem()
    return [
        ...new Set(designSystem.getClassList().map(([name]) => name)),
    ].toSorted()
}

/**
 * Every variant Tailwind knows, with its suggested values (`max-sm`,
 * `aria-checked`, `@md`) or an arbitrary value (`data-[x]`); from
 * `designSystem` or the default editor entry's.
 */
export const tailwindVariantList = async (
    designSystem?: DesignSystem,
): Promise<string[]> => {
    designSystem ??= await loadDesignSystem()
    const names = designSystem.getVariants().flatMap((variant) => {
        const separator = variant.hasDash ? '-' : ''
        if (variant.values.length > 0) {
            return variant.values.map(
                (value) => `${variant.name}${separator}${value}`,
            )
        }
        return variant.isArbitrary
            ? [`${variant.name}${separator}[x]`]
            : [variant.name]
    })
    return [...new Set(names)].toSorted()
}

/** Where the variant list is committed for the Rust coverage check. */
export const variantListPath = resolve(
    root,
    'fixtures/classname/tailwind-variants.txt',
)

/** Where the class list is committed for the Rust coverage check. */
export const classListPath = resolve(
    root,
    'fixtures/classname/tailwind-classes.txt',
)

/** The installed Tailwind version, recorded with the class list. */
export const tailwindVersion = (): string =>
    (require('tailwindcss/package.json') as { version: string }).version

/** A list file: a version header, then one entry per line. */
export const serializeList = (
    what: string,
    entries: readonly string[],
): string =>
    `# Tailwind CSS ${tailwindVersion()} + @rentnerkev/pdf/tailwind.css: ${what} (bun run fixtures:tailwind)\n${entries.join('\n')}\n`
