// Automatic JSX runtime: `jsxImportSource: '@rentnerkev/pdf'` imports this
// module as `@rentnerkev/pdf/jsx-runtime`.
import { createElement } from './jsx/element.ts'
import type { Component, Key, PdfElement } from './jsx/Types/element.types.ts'

export { Fragment } from './jsx/element.ts'
export type { JSX } from './jsx/Types/jsx.types.ts'

/**
 * Creates a lazy element. The JSX transform calls it for every tag; code
 * without a JSX transform can call it directly:
 * `jsx(Text, { className: 'text-sm', children: 'Hello' })`.
 */
export function jsx<P extends object>(
    type: Component<P>,
    props: NoInfer<P>,
    _key?: Key | null,
): PdfElement {
    return createElement(type, props)
}

/** Same as {@link jsx}; the transform uses it for static children arrays. */
export const jsxs = jsx
