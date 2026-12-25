import { type FSWatcher, watch } from 'node:fs'
import { resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { WatchOptions } from './Types/playground.types.ts'

// `bun run playground:dev` rebuilds the playground when its sources change:
// the app and examples (web/playground), the package it bundles (web/src)
// and the WebAssembly engine that `bun run build:wasm` writes to
// web/src/wasm/pkg. Its own output and the package's tests are ignored.

const root = fileURLToPath(new URL('../../', import.meta.url))

const watched = [
    { directory: resolve(root, 'web/playground'), ignore: ['dist'] },
    { directory: resolve(root, 'web/src'), ignore: ['tests'] },
] as const

const ignored = (filename: string, prefixes: readonly string[]): boolean => {
    const path = filename.replaceAll('/', sep)
    return prefixes.some(
        (prefix) => path === prefix || path.startsWith(prefix + sep),
    )
}

/**
 * Calls `rebuild` after changes, once per burst of events (`delayMs`, default
 * 150 ms) and never twice at the same time: changes during a rebuild start
 * one more rebuild after it. Returns a function that stops watching.
 */
export function watchPlayground({
    rebuild,
    delayMs = 150,
}: WatchOptions): () => void {
    let timer: ReturnType<typeof setTimeout> | undefined
    let running = false
    let pending = false

    const run = async (): Promise<void> => {
        if (running) {
            pending = true
            return
        }
        running = true
        try {
            await rebuild()
        } finally {
            running = false
            if (pending) {
                pending = false
                schedule()
            }
        }
    }

    const schedule = (): void => {
        clearTimeout(timer)
        timer = setTimeout(() => void run(), delayMs)
    }

    const watchers: FSWatcher[] = watched.map(({ directory, ignore }) =>
        watch(directory, { recursive: true }, (_event, filename) => {
            if (filename !== null && ignored(filename, ignore)) return
            schedule()
        }),
    )
    return () => {
        clearTimeout(timer)
        for (const watcher of watchers) watcher.close()
    }
}
