import { type Component, isElement, type RenderInput } from '@rentnerkev/pdf'
import { jsx } from '@rentnerkev/pdf/jsx-runtime'

function isRenderInput(value: unknown): value is RenderInput {
    return (
        isElement(value) ||
        (typeof value === 'object' &&
            value !== null &&
            Array.isArray((value as { pages?: unknown }).pages))
    )
}

/**
 * Imports a document module and returns its default export as render
 * input: a `Document` element, an IR document from the factories, or a
 * component without props. Bare imports resolve through the page's import
 * map, so the module shares the playground's `@rentnerkev/pdf` instance.
 */
export async function importDocument(url: string): Promise<RenderInput> {
    const exports = (await import(url)) as { default?: unknown }
    const value = exports.default
    if (typeof value === 'function') {
        return jsx(value as Component<Record<string, never>>, {})
    }
    if (isRenderInput(value)) return value
    throw new TypeError(
        'The document module must `export default` a <Document> element, a document from the factories, or a component without props.',
    )
}
