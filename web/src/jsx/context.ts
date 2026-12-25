import type { Context, ProviderProps, Scope } from './Types/context.types.ts'
import type { PdfNode } from './Types/element.types.ts'

const CONTEXT = Symbol.for('rentnerpdf.context')

// `undefined` while no component runs. Components run synchronously, so the
// scope of the running component is exact; after an `await` it is gone.
let current: Scope | null | undefined

/**
 * Creates a context with React-compatible naming, without React. Provide a
 * value with `<MyContext value={…}>` (or `<MyContext.Provider value={…}>`)
 * and read it with `useContext(MyContext)`.
 */
export function createContext<T>(defaultValue: T): Context<T> {
    function provide(props: ProviderProps<T>): PdfNode {
        return props.children
    }
    Object.defineProperty(provide, CONTEXT, { value: true })
    return Object.assign(provide, { Provider: provide, defaultValue })
}

/** Whether a component type is a context from `createContext`. */
export function isContext(type: unknown): type is Context<unknown> {
    return typeof type === 'function' && CONTEXT in type
}

/**
 * Returns the value of the nearest provider above the calling component, or
 * the context's default value.
 *
 * Call it while the component runs. In an `async` component, read context
 * before the first `await`: afterwards the component is no longer rendering
 * and `useContext` throws.
 */
export function useContext<T>(context: Context<T>): T {
    if (current === undefined) {
        throw new Error(
            'useContext() must be called while a component renders. In an async component, read context before the first await.',
        )
    }
    for (let scope = current; scope !== null; scope = scope.parent) {
        // The provider of `context` only ever stores values of type T.
        if (scope.context === context) return scope.value as T
    }
    return context.defaultValue
}

/** Whether a component of the own JSX runtime is rendering right now. */
export function isRendering(): boolean {
    return current !== undefined
}

/** Runs a component with `scope` as the provided context values. */
export function runInScope<R>(scope: Scope | null, run: () => R): R {
    const previous = current
    current = scope
    try {
        return run()
    } finally {
        current = previous
    }
}
