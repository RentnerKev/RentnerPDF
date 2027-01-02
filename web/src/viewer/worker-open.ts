import { utf8Encoder } from '../engine/bytes.ts'
import { normalizePassword } from '../engine/password.ts'
import { readBlob } from './blobs.ts'
import { decrypt } from './security-module.ts'
import type { ViewerRequest } from './Types/protocol.types.ts'
import type { PdfInitialView } from './Types/viewer.types.ts'
import type {
    LayoutExports,
    PdfExports,
    ViewerExports,
} from './Types/worker.types.ts'
import { prepareModule } from './worker-assets.ts'
import {
    acquireInstance,
    check,
    passwordRequired,
    viewerModule,
    write,
} from './worker-engine.ts'
import { readLayout } from './worker-layout.ts'
import { post } from './worker-port.ts'
import { runLayout } from './worker-supplies.ts'

/** Opens a document and tells the page about it, or what it needs first. */
export async function open({
    source,
    cachedModule,
    returnModule,
    password,
    isEncrypted,
    security,
    partial,
    skipsView = false,
}: Extract<ViewerRequest, { type: 'open' }>): Promise<
    ViewerExports | undefined
> {
    // The page keeps the module this worker compiles, unless it sent one or
    // may not compile WebAssembly.
    const isReturned = returnModule === true && cachedModule === undefined
    if ('layout' in source) {
        const [compiled, { ir, assets, fonts }] = await Promise.all([
            viewerModule('layout', cachedModule),
            readLayout(source.layout),
        ])
        const viewer = acquireInstance(compiled)
        if (!('rpdf_viewer_open_layout' in viewer))
            throw new Error('Expected the layout viewer module')
        const layoutViewer = viewer as LayoutExports
        const { fontFallback } = source.layout
        await runLayout(layoutViewer, () => {
            for (const [font, isDefault] of fonts) {
                write(layoutViewer, font)
                check(layoutViewer.rpdf_viewer_add_font(Number(isDefault)))
            }
            for (const { script, language, families } of fontFallback) {
                const names = [script, language ?? '', ...families]
                write(
                    layoutViewer,
                    utf8Encoder().encode(
                        names.map((name) => `${name}\0`).join(''),
                    ),
                )
                check(layoutViewer.rpdf_viewer_add_font_fallback())
            }
            for (const asset of assets) {
                write(layoutViewer, asset)
                check(layoutViewer.rpdf_viewer_add_asset())
            }
            write(layoutViewer, ir)
            check(layoutViewer.rpdf_viewer_open_layout())
        })
        return emitOpened(layoutViewer, compiled, isReturned, skipsView)
    }

    if (password !== undefined && password.length > 4096)
        throw new RangeError('PDF password is too long')
    if ((password !== undefined || isEncrypted) && !security)
        void prepareModule('security').catch(() => undefined)
    let [compiled, pdf] = (await Promise.all([
        viewerModule('pdf', cachedModule),
        source.bytes ?? readBlob(source.pdf),
    ])) as [object, Uint8Array | undefined]
    const viewer = acquireInstance(compiled)
    if (!('rpdf_viewer_open' in viewer))
        throw new Error('Expected the PDF viewer module')
    const pdfViewer = viewer as PdfExports
    let status = passwordRequired
    // The engine cannot open a file that is known to be encrypted.
    if (partial || !isEncrypted) {
        write(pdfViewer, pdf!)
        // Few files are encrypted: free the copy, and read those again.
        pdf = undefined
        status = pdfViewer.rpdf_viewer_open()
        let missing = pdfViewer.rpdf_viewer_take_missing() >>> 0
        const isOptional = !missing && !status && !skipsView
        if (partial && isOptional) {
            // In a part of the file, its objects can be missing, too.
            initialView(pdfViewer)
            missing = pdfViewer.rpdf_viewer_take_missing() >>> 0
        }
        if (partial && (missing || status)) {
            post({
                type: 'missing',
                id: missing,
                isOptional,
                cachedModule: isReturned ? compiled : undefined,
            })
            return undefined
        }
    }
    let decryption: object | undefined
    if (status === passwordRequired) {
        decryption = await viewerModule('security', security)
        pdf ??= await readBlob(source.pdf)
        // Without a password, try the empty one: it opens the files that only
        // have an owner password.
        const prepared = normalizePassword(password ?? '')
        let decrypted = decrypt(decryption, pdf, utf8Encoder().encode(prepared))
        // Some programs hash the password as it was typed.
        if (decrypted === passwordRequired && prepared !== (password ?? ''))
            decrypted = decrypt(decryption, pdf, utf8Encoder().encode(password))
        pdf = undefined
        if (typeof decrypted === 'number') status = decrypted
        else {
            write(pdfViewer, decrypted)
            status = pdfViewer.rpdf_viewer_open_decrypted()
        }
    }
    if (status === passwordRequired) {
        post({
            type: 'locked',
            cachedModule: isReturned ? compiled : undefined,
        })
        return undefined
    }
    check(status)
    return emitOpened(
        pdfViewer,
        compiled,
        isReturned,
        skipsView,
        returnModule === true && !security ? decryption : undefined,
    )
}

const layouts = ['single', 'spread', 'spread-after-cover'] as const
const sidebars = ['outline', 'thumbnails', 'attachments', 'none'] as const

/** Reads the numbers of `rpdf_viewer_initial_view`. */
function initialView(viewer: ViewerExports): PdfInitialView | undefined {
    const [page = 0, zoom = 0, arrangement = 0, tab = 0] = [0, 1, 2, 3].map(
        (part) => viewer.rpdf_viewer_initial_view(part),
    )
    if (!page && !zoom && !arrangement && !tab) return undefined
    const layout = layouts[Math.abs(arrangement) - 1]
    const sidebar = sidebars[tab - 1]
    return {
        ...(page && { page }),
        ...(zoom > 0 && { zoom: Math.round(zoom * 10_000) / 10_000 }),
        ...(zoom < 0 && { zoom: zoom === -1 ? 'page' : 'page-width' }),
        ...(layout && { layout }),
        ...(arrangement < 0 && { scroll: false }),
        ...(sidebar && { sidebar }),
    }
}

function emitOpened(
    viewer: ViewerExports,
    compiled: object,
    isReturned: boolean,
    skipsView: boolean,
    security?: object,
): ViewerExports {
    const sizes = new Float64Array(viewer.rpdf_viewer_page_count() * 2)
    for (let i = 0; i < sizes.length; i += 2) {
        sizes[i] = viewer.rpdf_viewer_page_width(i / 2)
        sizes[i + 1] = viewer.rpdf_viewer_page_height(i / 2)
    }
    post(
        {
            type: 'opened',
            encrypted:
                'rpdf_viewer_is_encrypted' in viewer &&
                Boolean((viewer as PdfExports).rpdf_viewer_is_encrypted()),
            sizes,
            initialView: skipsView ? undefined : initialView(viewer),
            cachedModule: isReturned ? compiled : undefined,
            security,
        },
        [sizes.buffer],
    )
    return viewer
}
