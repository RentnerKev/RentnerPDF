import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, resolve } from 'node:path'
import type { Stylesheet, TailwindCompile } from './Types/playground.ts'

const require = createRequire(import.meta.url)

const read = async (path: string): Promise<Stylesheet> => ({
    path,
    base: dirname(path),
    content: await readFile(path, 'utf8'),
})

/**
 * Every token of the sources that could be a class, the way Tailwind's
 * scanner sees them; Tailwind ignores the ones that are no utility.
 */
const candidatesOf = (sources: readonly string[]): string[] => [
    ...new Set(
        sources.flatMap((source) => source.match(/[^\s"'`{}<>=;]+/g) ?? []),
    ),
]

/**
 * Compiles the playground's CSS entry with the installed `tailwindcss`
 * (a root dev dependency) for the classes used in `sources`; no Tailwind
 * CLI or bundler plugin is needed.
 */
export async function compileCss(
    entry: string,
    sources: readonly string[],
): Promise<string> {
    const { compile } = (await import('tailwindcss')) as unknown as {
        compile: TailwindCompile
    }
    const compiler = await compile(await readFile(entry, 'utf8'), {
        base: dirname(entry),
        loadStylesheet: (id, base) =>
            read(
                id.startsWith('.')
                    ? resolve(base, id)
                    : require.resolve(
                          id === 'tailwindcss' ? 'tailwindcss/index.css' : id,
                      ),
            ),
    })
    return compiler.build(candidatesOf(sources))
}
