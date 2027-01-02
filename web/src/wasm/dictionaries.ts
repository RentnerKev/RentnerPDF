// The dictionaries for the line breaks of Thai, Lao, Khmer and Myanmar text.
// The engines for browsers come without them: they name the ones that a text
// needs, and the worker loads these files and runs the engine again.
import type { DictionaryHost } from './Types/dictionary-host.types.ts'

/** The files in `wasm/pkg/`, in the order of the engine's slots. */
export const dictionaryFiles = [
    'rentnerpdf_dictionary_thai.bin',
    'rentnerpdf_dictionary_lao.bin',
    'rentnerpdf_dictionary_khmer.bin',
    'rentnerpdf_dictionary_myanmar.bin',
] as const

/**
 * A dictionary loads during a render, and the documents behind it wait: one
 * that never arrives has to fail.
 */
export const dictionaryTimeoutMs = 60_000

/**
 * The result of `run`, which runs again each time the engine has got the
 * dictionaries that the last run missed.
 */
export async function withDictionaries<T>(
    run: () => T,
    { takeMissing, supply }: DictionaryHost,
): Promise<T> {
    for (;;) {
        let result: { readonly value: T } | { readonly error: unknown }
        try {
            result = { value: run() }
        } catch (error) {
            result = { error }
        }
        const slots = takeMissing()
        if (slots === 0) {
            if ('error' in result) throw result.error
            return result.value
        }
        // eslint-disable-next-line no-await-in-loop -- the next run needs the files
        await Promise.all(
            dictionaryFiles.map(async (_, slot) => {
                if (slots & (1 << slot)) await supply(slot)
            }),
        )
    }
}
