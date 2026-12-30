import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { addLines, readLcov, type Coverage } from './lcov.ts'
import { run } from './run.ts'
import { repositoryPath, root, typeScriptSources } from './sources.ts'

const glue = 'rentnerpdf_wasm.js'
const module = 'rentnerpdf_wasm_bg.wasm'

/** `@rentnerkev/pdf/ai` finds its package by its own place, so its tests run unchanged copies. */
const aiCopy = /\/rentnerpdf-ai-[^/]+\/dist\/ai\.ts$/

/** Runs tests with line coverage and returns the lines of the package. */
function measure(
    directory: string,
    tests: readonly string[],
    env: Readonly<Record<string, string>>,
): Coverage {
    run(
        process.execPath,
        [
            'test',
            '--tsconfig-override',
            'tsconfig.type-tests.json',
            // Debug builds of the engine exceed the default of 5 s.
            '--timeout=60000',
            '--coverage',
            '--coverage-reporter=lcov',
            `--coverage-dir=${directory}`,
            ...tests,
        ],
        { cwd: root, env },
    )
    const sources = new Set(typeScriptSources())
    return readLcov(
        readFileSync(resolve(directory, 'lcov.info'), 'utf8'),
        (reported) => {
            const path = repositoryPath(reported)
            const file = aiCopy.test(path) ? 'web/src/ai.ts' : path
            return sources.has(file) ? file : undefined
        },
    )
}

/**
 * A WebAssembly package whose glue is `web/src/wasm/abi.ts` itself. The
 * tests otherwise load the bundle in `web/src/wasm/pkg`, whose lines Bun
 * cannot assign to the sources.
 */
function glueFromSources(directory: string): string {
    mkdirSync(directory, { recursive: true })
    copyFileSync(
        resolve(root, 'web/src/wasm/pkg', module),
        resolve(directory, module),
    )
    const source = JSON.stringify(
        pathToFileURL(resolve(root, 'web/src/wasm/abi.ts')).href,
    )
    const path = resolve(directory, glue)
    writeFileSync(
        path,
        `export * from ${source}\nexport { default } from ${source}\n`,
    )
    return path
}

/**
 * Runs the package tests with Bun's line coverage and returns the lines of
 * `web/src`. Needs the WebAssembly and package builds; `env` names the native
 * library.
 */
export function measureTypeScript(
    directory: string,
    env: Readonly<Record<string, string>>,
): Coverage {
    const coverage = measure(
        resolve(directory, 'tests'),
        ['./web', './scripts/tests'],
        env,
    )
    const wasm = measure(resolve(directory, 'wasm'), ['web/src/tests/wasm'], {
        ...env,
        RENTNERPDF_WASM_PATH: glueFromSources(resolve(directory, 'glue')),
    })
    for (const [file, lines] of wasm) addLines(coverage, file, lines)
    // Bun leaves out files that no test loads: all their lines are uncovered.
    const loaded = measure(
        resolve(directory, 'sources'),
        ['./scripts/coverage/load-sources.test.ts'],
        env,
    )
    for (const [file, lines] of loaded) {
        addLines(
            coverage,
            file,
            Array.from(lines.keys(), (line) => [line, 0] as const),
        )
    }
    return coverage
}
