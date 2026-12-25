// A preview session outside of React, with what it reported.
import { document, page, text, type Engine } from '../../index.ts'
import type { LiveDocument } from '../../preview/document.ts'
import { PreviewSession } from '../../preview/session.ts'
import type {
    PreviewRender,
    PreviewSnapshot,
} from '../../preview/Types/session.types.ts'
import type { canvas } from './fake-canvas.ts'

/** One line per page. */
export function pages(...lines: string[]) {
    return document(
        { title: 'Preview' },
        lines.map((line) => page({}, [text(line)])),
    )
}

export type Input = ReturnType<typeof pages>

/** A copy has no mark: the answer of a server. */
export function remoteRender(engine: Engine) {
    return async (
        input: Input,
        { request }: { readonly request: string },
    ): Promise<Uint8Array<ArrayBuffer>> =>
        new Uint8Array(await engine.renderPreview(input, { request }))
}

/** A session with the snapshots and errors it reported. */
export function start(render: PreviewRender<Input>) {
    const snapshots: PreviewSnapshot[] = []
    const errors: unknown[] = []
    let notify: (() => void) | undefined
    const session = new PreviewSession<Input>({
        render,
        onChange(snapshot) {
            snapshots.push(snapshot)
            notify?.()
        },
        onError(error) {
            errors.push(error)
            notify?.()
        },
    })
    session.connect()
    function next() {
        return new Promise<void>((resolve) => {
            notify = resolve
        })
    }
    return {
        session,
        snapshots,
        errors,
        next,
        show: async (input: Input): Promise<LiveDocument> => {
            const changed = next()
            session.update(input)
            await changed
            const last = snapshots.at(-1)
            if (errors.length > 0) throw errors.pop()
            if (last?.kind !== 'pages') throw new Error('expected pages')
            return last.document
        },
    }
}

export function paint(
    live: LiveDocument,
    surface: ReturnType<typeof canvas>,
    index: number,
    signal: AbortSignal,
    scale = 1,
) {
    const [method] = Object.getOwnPropertySymbols(Object.getPrototypeOf(live))
    return (
        live as unknown as Record<
            symbol,
            (...args: unknown[]) => Promise<boolean>
        >
    )[method!]!(surface, index, { scale, signal, priority: 'visible' })
}

export async function textOf(live: LiveDocument, index: number) {
    return (await live.getPageContent(index)).text
        .map((run) => run.text)
        .join(' ')
}
