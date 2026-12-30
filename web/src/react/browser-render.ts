// Renders documents of React components on the page: React writes the markup,
// and the engine turns it into a PDF, normally in its worker. `react-dom/static`
// would be smaller, but Next.js has no build of it for browsers.
import type { ReactElement } from 'react'
import { renderToReadableStream } from 'react-dom/server.browser'
import { findInternals } from '../engine/markup.ts'
import type { EngineInternals } from '../engine/Types/markup.types.ts'
import type {
    PreviewOptions,
    RenderOptions,
} from '../engine/Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
} from '../engine/Types/render-result.types.ts'
import { readStream } from './read-stream.ts'
import {
    renderElementDetailed,
    renderElementPreview,
} from './render-element.ts'
import type {
    ElementRenderer,
    Prerendered,
    PrerenderMarkup,
} from './Types/render.types.ts'

let isRestoring = false

/**
 * Gives the contexts of the page their values back. React's renderer leaves
 * those of the document in place after each step of its work, and a component
 * of the page without a provider would read them. A render without contexts
 * takes them away again.
 */
function restoreContexts(): void {
    if (isRestoring) return
    isRestoring = true
    // Right after the step in progress, before the page can render.
    queueMicrotask(async () => {
        isRestoring = false
        const stream = await renderToReadableStream(null)
        await stream.cancel()
    })
}

/** The whole markup, like `prerender` of `react-dom/static`. */
async function prerender(
    ...[node, options]: Parameters<PrerenderMarkup>
): Promise<Prerendered> {
    try {
        const stream = await renderToReadableStream(node, options)
        await stream.allReady
        return { markup: await readStream(stream), postponed: false }
    } finally {
        restoreContexts()
    }
}

/** The part of an engine that renders markup. */
function markupEngine(engine: object): EngineInternals {
    const found = findInternals(engine)
    if (found === undefined) {
        throw new TypeError(
            'A document of React components needs an engine of createWorkerEngine() or createEngine(), but `engine` is another object',
        )
    }
    return found
}

function rendererOf(engine: object): ElementRenderer {
    return {
        prerender,
        onComponent: restoreContexts,
        open: async () => markupEngine(engine),
    }
}

/** Renders a document of React components with `engine`. */
export function renderReactDocument(
    element: ReactElement,
    engine: object,
    options: RenderOptions,
): Promise<RenderResult> {
    return renderElementDetailed(element, options, rendererOf(engine))
}

/** The pages of such a document that a live preview asks for. */
export function renderReactPages(
    element: ReactElement,
    engine: object,
    options: PreviewOptions,
): Promise<PdfBytes> {
    return renderElementPreview(element, options, rendererOf(engine))
}
