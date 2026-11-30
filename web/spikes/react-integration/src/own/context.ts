import type { PdfNode } from './element.ts'

const CONTEXT = Symbol.for('rentnerpdf.context')

/**
 * A context object; usable as a provider (`<Theme value={…}>`) and through
 * `.Provider`, with React-compatible naming but without React.
 */
export interface Context<T> {
    (props: { value: T; children?: PdfNode }): PdfNode
    readonly Provider: Context<T>
    readonly defaultValue: T
    readonly [CONTEXT]: true
}

/** Immutable provider chain captured per element during rendering. */
export interface Scope {
    readonly context: Context<unknown>
    readonly value: unknown
    readonly parent: Scope | null
}

const NOT_RENDERING = Symbol('not rendering')
let currentScope: Scope | null | typeof NOT_RENDERING = NOT_RENDERING

export function createContext<T>(defaultValue: T): Context<T> {
    const provider = ((props: { children?: PdfNode }) =>
        props.children) as unknown as Context<T>
    Object.defineProperties(provider, {
        Provider: { value: provider },
        defaultValue: { value: defaultValue },
        [CONTEXT]: { value: true },
    })
    return provider
}

export function isContext(type: unknown): type is Context<unknown> {
    return (
        typeof type === 'function' &&
        (type as { [CONTEXT]?: true })[CONTEXT] === true
    )
}

/**
 * Reads the nearest provider value. Must be called synchronously while a
 * component runs: in an `async` component, before the first `await`.
 */
export function useContext<T>(context: Context<T>): T {
    if (currentScope === NOT_RENDERING) {
        throw new Error(
            'useContext() must be called while a component renders; in async components call it before the first await',
        )
    }
    for (let scope = currentScope; scope !== null; scope = scope.parent) {
        if (scope.context === context) return scope.value as T
    }
    return context.defaultValue
}

/** Runs a component with `scope` as the active provider chain. */
export function withScope<R>(scope: Scope | null, run: () => R): R {
    const previous = currentScope
    currentScope = scope
    try {
        return run()
    } finally {
        currentScope = previous
    }
}
