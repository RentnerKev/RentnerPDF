// Prints for each way to render whether the input and the evaluated document
// are freed while the engine still renders (see document-memory.test.ts).
// Node.js cannot run the sources, so this uses the built package.
import type { RenderInput } from '../../index.ts'

const dist = new URL('../../../../dist/', import.meta.url)
const { createEngine, Document, Page, Text }: typeof import('../../index.ts') =
    await import(new URL('index.js', dist).href)
const { jsx }: typeof import('../../jsx-runtime.ts') = await import(
    new URL('jsx-runtime.js', dist).href
)

const collectGarbage = globalThis.gc
if (collectGarbage === undefined) throw new Error('Run with --expose-gc')

const engine = await createEngine()

/**
 * Uses the runtime of production builds: the JSX of a development build keeps
 * the document for the source locations of its warnings.
 */
async function freedDuringRender(
    render: (input: RenderInput) => Promise<unknown>,
): Promise<boolean> {
    const state: { rendering: boolean; held: WeakRef<object>[] } = {
        rendering: true,
        held: [],
    }
    // Only the input refers to its properties, and after the evaluation only
    // the evaluated document refers to the style.
    function input(): RenderInput {
        const props = { title: 'Report' }
        state.held.push(new WeakRef(props))
        return jsx(Report, { data: props })
    }
    function Report() {
        const style = { color: '#123456' }
        state.held.push(new WeakRef(style))
        const lines = Array.from({ length: 8000 }, (_, index) =>
            jsx(Text, { style, children: `Line ${index} with some words` }),
        )
        return jsx(Document, { children: jsx(Page, { children: lines }) })
    }
    const work = render(input()).finally(() => {
        state.rendering = false
    })
    let isFreed = false
    while (state.rendering && !isFreed) {
        // eslint-disable-next-line no-await-in-loop -- the render goes on meanwhile
        await new Promise((resolve) => {
            setTimeout(resolve, 1)
        })
        collectGarbage?.()
        isFreed =
            state.rendering &&
            state.held.length === 2 &&
            state.held.every((held) => held.deref() === undefined)
    }
    await work
    return isFreed
}

/** Tries again, because a render can end before the first collection. */
async function freed(
    render: (input: RenderInput) => Promise<unknown>,
): Promise<boolean> {
    for (let attempt = 0; attempt < 5; attempt += 1) {
        // eslint-disable-next-line no-await-in-loop -- one render at a time
        if (await freedDuringRender(render)) return true
    }
    return false
}

function onWarning(): void {
    return undefined
}

const { signal } = new AbortController()
/** Once an element had an unknown property, the engine looks for others. */
async function afterUnknownProperty(): Promise<boolean> {
    const props = { children: 'Text', language: 'de' }
    const { warnings } = await engine.renderDetailed(
        jsx(Document, { children: jsx(Page, { children: jsx(Text, props) }) }),
    )
    if (warnings[0]?.code !== 'UNKNOWN_PROPERTY')
        throw new Error('Expected a warning for the unknown property')
    return freed((input) => engine.renderDetailed(input))
}

const results = {
    render: await freed((input) => engine.render(input)),
    signal: await freed((input) => engine.render(input, { signal })),
    onWarning: await freed((input) => engine.render(input, { onWarning })),
    renderDetailed: await freed((input) => engine.renderDetailed(input)),
    renderPreview: await freed((input) => engine.renderPreview(input)),
    afterUnknownProperty: await afterUnknownProperty(),
}
await engine.close()
console.log(JSON.stringify(results))
