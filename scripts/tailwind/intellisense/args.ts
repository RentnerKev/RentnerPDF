import type {
    IntellisenseMode,
    IntellisenseOptions,
} from './Types/intellisense.types.ts'

const modes: ReadonlySet<string> = new Set(['bun', 'tanstack', 'all'])

function isMode(value: string): value is IntellisenseMode {
    return modes.has(value)
}

/**
 * Reads `[bun|tanstack|all] [--tanstack-source <path>] [--keep]`. The path
 * after `--tanstack-source` is never the mode, and an unknown mode throws
 * instead of running no scenario.
 */
export function parseIntellisenseArgs(
    args: readonly string[],
    defaultSource: string,
): IntellisenseOptions {
    const sourceIndex = args.indexOf('--tanstack-source')
    const source = sourceIndex === -1 ? undefined : args[sourceIndex + 1]
    if (sourceIndex !== -1 && (source === undefined || source.startsWith('--')))
        throw new Error('--tanstack-source needs a path')
    const mode =
        args.find(
            (arg, index) =>
                !arg.startsWith('--') &&
                (sourceIndex === -1 || index !== sourceIndex + 1),
        ) ?? 'all'
    if (!isMode(mode))
        throw new Error(`Unknown mode ${mode}; expected bun, tanstack or all`)
    return {
        mode,
        keep: args.includes('--keep'),
        tanstackSource: source ?? defaultSource,
    }
}
