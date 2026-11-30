import { expect, test } from 'bun:test'
import type * as Own from '../../own/components.ts'
import type * as ReactComponents from '../../react/components.ts'

/** Exact type equality (fails on `any` and on optional/readonly differences). */
type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false

/** Props without the runtime-specific node props. */
type DataProps<P> = Omit<P, 'children' | 'header' | 'footer'>

type Name = keyof typeof Own & keyof typeof ReactComponents
type OwnProps<K extends Name> = DataProps<Parameters<(typeof Own)[K]>[0]>
type ReactProps<K extends Name> = DataProps<
    Parameters<(typeof ReactComponents)[K]>[0]
>
type Same<K extends Name> = Equal<OwnProps<K>, ReactProps<K>>

// Compile-time contract (checked by `bun run typecheck`): every component has
// identical data props in both paths.
const identical: {
    [K in Name]: Same<K>
} = {
    Document: true,
    Page: true,
    View: true,
    Text: true,
    Span: true,
    Image: true,
    Table: true,
    Row: true,
    Cell: true,
    PageNumber: true,
    TotalPages: true,
}

test('own runtime and React components share prop types', () => {
    expect(Object.values(identical).every(Boolean)).toBe(true)
})
