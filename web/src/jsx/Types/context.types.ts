import type { PdfNode } from './element.types.ts'

export interface ProviderProps<T> {
    readonly value: T
    readonly children?: PdfNode
}

/** Renders its children with `value` as the context's current value. */
export type Provider<T> = (props: ProviderProps<T>) => PdfNode

/**
 * A context from `createContext`. Render the context itself or its
 * `Provider` (React-compatible alias) to provide a value.
 */
export interface Context<T> extends Provider<T> {
    readonly Provider: Provider<T>
    readonly defaultValue: T
    /** Name shown in component stacks. */
    displayName?: string
}

/** Immutable chain of provided values, captured per element while rendering. */
export interface Scope {
    readonly context: Provider<unknown>
    readonly value: unknown
    readonly parent: Scope | null
}
