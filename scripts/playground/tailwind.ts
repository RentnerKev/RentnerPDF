import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, resolve } from 'node:path'
import type { Stylesheet, TailwindCompile } from './Types/playground.types.ts'

async function read(path: string): Promise<Stylesheet> {
    return {
        path,
        base: dirname(path),
        content: await readFile(path, 'utf8'),
    }
}

/**
 * Every token of the sources that could be a class, the way Tailwind's
 * scanner sees them; Tailwind ignores the ones that are no utility.
 */
function candidatesOf(sources: readonly string[]): string[] {
    return [
        ...new Set(
            sources.flatMap((source) => source.match(/[^\s"'`{}<>=;]+/g) ?? []),
        ),
    ]
}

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
                    : createRequire(resolve(base, 'package.json')).resolve(
                          id === 'tailwindcss' ? 'tailwindcss/index.css' : id,
                      ),
            ),
    })
    // Tailwind's low-level compiler leaves @source discovery to its caller.
    // The select and tooltip stylesheets point at their own compiled JS.
    const files = compiler.sources.flatMap(({ base, pattern, negated }) =>
        !negated && pattern === './dist/**/*.js'
            ? [...new Bun.Glob(pattern).scanSync({ cwd: base, absolute: true })]
            : [],
    )
    const components = await Promise.all(
        files.map((path) => readFile(path, 'utf8')),
    )
    return compiler.build(candidatesOf([...sources, ...components]))
}
