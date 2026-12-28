import { afterAll, beforeAll, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    Page,
    Text,
    type Engine,
    type RenderInput,
} from '../../index.ts'
import { jsx } from '../../jsx-runtime.ts'

let engine: Engine
beforeAll(async () => {
    engine = await createEngine()
})
afterAll(() => engine.close())

/**
 * Whether the evaluated document is freed while the engine still renders.
 * It uses the runtime of production builds: the JSX of a development build
 * keeps the document for the source locations of its warnings.
 */
async function freedDuringRender(
    render: (input: RenderInput) => Promise<unknown>,
): Promise<boolean> {
    const state: { rendering: boolean; style?: WeakRef<object> } = {
        rendering: true,
    }
    // Only the evaluated document refers to the style after the evaluation.
    function Report() {
        const style = { color: '#123456' }
        state.style = new WeakRef(style)
        const lines = Array.from({ length: 8000 }, (_, index) =>
            jsx(Text, { style, children: `Line ${index} with some words` }),
        )
        return jsx(Document, { children: jsx(Page, { children: lines }) })
    }
    const work = render(jsx(Report, {})).finally(() => {
        state.rendering = false
    })
    let isFreed = false
    while (state.rendering && !isFreed) {
        // eslint-disable-next-line no-await-in-loop -- the render goes on meanwhile
        await Bun.sleep(1)
        Bun.gc(true)
        isFreed =
            state.rendering &&
            state.style !== undefined &&
            state.style.deref() === undefined
    }
    await work
    return isFreed
}

/**
 * Tries several renders: Bun's garbage collector also keeps what an old value
 * on the stack seems to point to, so it can miss the document of one render.
 */
async function freed(
    render: (input: RenderInput) => Promise<unknown>,
): Promise<boolean> {
    for (let attempt = 0; attempt < 5; attempt += 1) {
        // eslint-disable-next-line no-await-in-loop -- one render at a time
        if (await freedDuringRender(render)) return true
    }
    return false
}

test('a render does not keep the evaluated document in memory', async () => {
    expect(await freed((input) => engine.render(input))).toBe(true)
    expect(await freed((input) => engine.renderDetailed(input))).toBe(true)
})
