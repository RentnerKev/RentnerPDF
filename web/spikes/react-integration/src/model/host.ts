/**
 * Host components are the RentnerPDF primitives. The own runtime and the
 * element walker recognize them through this marker and build IR nodes from
 * their props instead of calling them.
 */
export const HOST = Symbol.for('rentnerpdf.host')

export type HostTag =
    | 'document'
    | 'page'
    | 'view'
    | 'text'
    | 'span'
    | 'image'
    | 'table'
    | 'row'
    | 'cell'
    | 'pageNumber'
    | 'totalPages'

interface HostMarked {
    readonly [HOST]?: HostTag
}

/** Returns the host tag of a component, or `undefined` for user components. */
export function hostTagOf(type: unknown): HostTag | undefined {
    return typeof type === 'function' ? (type as HostMarked)[HOST] : undefined
}

/** Marks a component function as a host primitive. */
export function markHost<T extends object>(component: T, tag: HostTag): T {
    Object.defineProperty(component, HOST, { value: tag })
    return component
}
