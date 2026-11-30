import {
    type Component,
    ELEMENT,
    type PdfElement,
    type SourceLocation,
} from './element.ts'

export { Fragment, type JSX } from './jsx-runtime.ts'

/** Dev JSX runtime: records the JSX source location for error messages. */
export function jsxDEV(
    type: Component,
    props: Record<string, unknown>,
    _key: string | undefined,
    _isStatic: boolean,
    source?: SourceLocation,
): PdfElement {
    return source === undefined
        ? { $$typeof: ELEMENT, type, props }
        : { $$typeof: ELEMENT, type, props, source }
}
