// Validation of the `createEngine` options the bindings take as numbers:
// threads, cache sizes and resource limits (D-11, D-14). Invalid values
// throw before an engine is created.
import type { EngineOptions } from './Types/engine.types.ts'
import type { Limits } from './Types/limits.types.ts'

const MAX_CACHE_SIZE = 2 ** 32 - 1

/** More threads than this are a mistake, not a machine. */
const MAX_THREADS = 1024

const LIMIT_NAMES = [
    'maxInputBytes',
    'maxPages',
    'maxNodes',
    'maxDepth',
    'maxClassNameBytes',
    'maxClasses',
    'maxAssetBytes',
    'maxImagePixels',
    'maxTotalImagePixels',
    'maxLetterheadParseBytes',
    'maxSvgElements',
    'maxTextBytes',
    'maxFontBytes',
] as const satisfies readonly (keyof Limits)[]

type LimitName = (typeof LIMIT_NAMES)[number]

const limitNames: ReadonlySet<string> = new Set(LIMIT_NAMES)

export const isLimitName = (name: string): name is LimitName =>
    limitNames.has(name)

/** The binding options derived from `EngineOptions`. */
interface EngineNumbers {
    readonly imageCacheBytes: number | undefined
    readonly shapedRunsMax: number | undefined
    readonly threads: number | undefined
    readonly limits: Limits | undefined
}

const cacheSize = (
    name: string,
    value: number | undefined,
): number | undefined => {
    if (value === undefined) return undefined
    if (!Number.isInteger(value) || value < 0 || value > MAX_CACHE_SIZE) {
        throw new RangeError(
            `cache.${name} must be an integer from 0 to ${MAX_CACHE_SIZE}; got ${value}`,
        )
    }
    return value
}

const threadCount = ({ threads }: EngineOptions): number | undefined => {
    if (threads === undefined || threads === 'auto') return undefined
    if (!Number.isInteger(threads) || threads < 1 || threads > MAX_THREADS) {
        throw new RangeError(
            `threads must be 'auto' or an integer from 1 to ${MAX_THREADS}; got ${String(threads)}`,
        )
    }
    return threads
}

const limitValues = ({ limits }: EngineOptions): Limits | undefined => {
    if (limits === undefined) return undefined
    if (limits === 'unlimited') {
        return Object.fromEntries(
            LIMIT_NAMES.map((name) => [name, Number.POSITIVE_INFINITY]),
        )
    }
    if (typeof limits !== 'object' || limits === null) {
        throw new TypeError(
            `limits must be an object or 'unlimited'; got ${String(limits)}`,
        )
    }
    const checked: Partial<Record<LimitName, number>> = {}
    for (const [name, value] of Object.entries(limits)) {
        if (!isLimitName(name)) {
            throw new TypeError(
                `unknown limit ${name}; limits are ${LIMIT_NAMES.join(', ')}`,
            )
        }
        if (value === undefined) continue
        if (
            typeof value !== 'number' ||
            !(
                value === Number.POSITIVE_INFINITY ||
                (Number.isSafeInteger(value) && value >= 0)
            )
        ) {
            throw new RangeError(
                `limits.${name} must be a non-negative integer or Infinity; got ${String(value)}`,
            )
        }
        checked[name] = value
    }
    return checked
}

/** Validates the numeric engine options. */
export function engineNumbers(options: EngineOptions): EngineNumbers {
    return {
        imageCacheBytes: cacheSize(
            'imageBytesMax',
            options.cache?.imageBytesMax,
        ),
        shapedRunsMax: cacheSize('shapedRunsMax', options.cache?.shapedRunsMax),
        threads: threadCount(options),
        limits: limitValues(options),
    }
}
