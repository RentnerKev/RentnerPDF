// Development JSX runtime (`@rentnerkev/pdf/jsx-dev-runtime`): TypeScript's
// `react-jsxdev`, Bun and Vite in development use it. It records where each
// element was written, so errors and warnings can point at the JSX source.
import { createElement } from './jsx/element.ts'
import { captureCallSite } from './jsx/source.ts'
import type {
    Component,
    Key,
    PdfElement,
    SourceLocation,
} from './jsx/Types/element.types.ts'

export { Fragment } from './jsx/element.ts'
export type { JSX } from './jsx/Types/jsx.types.ts'

// Transforms pass `{ fileName, lineNumber, columnNumber }`; Bun passes
// nothing, and an empty file name would only produce useless locations.
function isSource(
    source: SourceLocation | undefined,
): source is SourceLocation {
    return (
        source !== undefined &&
        typeof source.fileName === 'string' &&
        source.fileName !== '' &&
        typeof source.lineNumber === 'number'
    )
}

/**
 * Creates a lazy element and records its JSX source location: the one the
 * transform passes, or else the call site of the element.
 */
export function jsxDEV<P extends object>(
    type: Component<P>,
    props: NoInfer<P>,
    _key?: Key | null,
    _isStaticChildren?: boolean,
    source?: SourceLocation,
): PdfElement {
    if (isSource(source)) return createElement(type, props, source)
    const element = createElement(type, props)
    captureCallSite(element, jsxDEV)
    return element
}
