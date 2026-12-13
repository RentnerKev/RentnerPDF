import type {
    BackendImageDiagnostic,
    BackendRenderResult,
    BackendWarning,
    BackendWrapDiagnostic,
} from './Types/backend.ts'
import type { SourceLocator } from './Types/errors.ts'
import type {
    ImageDiagnostic,
    ImageEmbedding,
    PdfBytes,
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
    WrapDiagnostic,
    WrapReason,
} from './Types/render-result.ts'

/**
 * The bindings return fresh buffers backed by an `ArrayBuffer` (a Node.js
 * `Buffer` or a copy out of WebAssembly memory); this states it for the
 * types and copies anything else.
 */
export const pdfBytes = (bytes: Uint8Array): PdfBytes =>
    bytes.buffer instanceof ArrayBuffer
        ? (bytes as PdfBytes)
        : new Uint8Array(bytes)

const warningCodes: ReadonlySet<string> =
    /* @__PURE__ */ new Set<RentnerPdfWarningCode>([
        'UNKNOWN_CLASS',
        'INVALID_VALUE',
        'UNSUPPORTED_CLASS',
        'IGNORED_VARIANT',
        'NO_EFFECT',
        'INVALID_THEME',
        'UNKNOWN_ROLE',
        'MISSING_ALT_TEXT',
        'MISSING_GLYPH',
        'UNSUPPORTED_SVG_FEATURE',
    ])

export const isWarningCode = (value: string): value is RentnerPdfWarningCode =>
    warningCodes.has(value)

/** Converts a binding's warning; `locate` adds the JSX source of its node. */
export const toWarning = (
    { code, message, path, className, suggestion }: BackendWarning,
    locate: SourceLocator | undefined,
): RenderWarning => {
    if (!isWarningCode(code)) {
        throw new TypeError(`unknown warning code from the engine: ${code}`)
    }
    const source = path === undefined ? undefined : locate?.(path)
    return {
        code,
        message,
        ...(path === undefined ? {} : { path }),
        ...(className === undefined ? {} : { className }),
        ...(suggestion === undefined ? {} : { suggestion }),
        ...(source === undefined ? {} : { source }),
    }
}

const wrapReasons: ReadonlySet<string> = /* @__PURE__ */ new Set<WrapReason>([
    'KEEP_WITH_NEXT',
    'KEEP_TOGETHER',
    'KEEP_TOGETHER_TOO_TALL',
    'WIDOWS_ORPHANS',
    'DOES_NOT_FIT',
    'FORCED_OVERSIZE',
])

const isWrapReason = (value: string): value is WrapReason =>
    wrapReasons.has(value)

const toDiagnostic = (
    { pageIndex, path, reason, message }: BackendWrapDiagnostic,
    locate: SourceLocator | undefined,
): WrapDiagnostic => {
    if (!isWrapReason(reason)) {
        throw new TypeError(`unknown wrap reason from the engine: ${reason}`)
    }
    const source = locate?.(path)
    return {
        pageIndex,
        path,
        reason,
        message,
        ...(source === undefined ? {} : { source }),
    }
}

const imageEmbeddings: ReadonlySet<string> =
    /* @__PURE__ */ new Set<ImageEmbedding>([
        'jpeg-pass-through',
        'png-pass-through',
        'decoded',
    ])

const isImageEmbedding = (value: string): value is ImageEmbedding =>
    imageEmbeddings.has(value)

const toImageDiagnostic = (
    { embedding, ...image }: BackendImageDiagnostic,
    locate: SourceLocator | undefined,
): ImageDiagnostic => {
    if (!isImageEmbedding(embedding)) {
        throw new TypeError(
            `unknown image embedding from the engine: ${embedding}`,
        )
    }
    const source = locate?.(image.path)
    return {
        ...image,
        embedding,
        ...(source === undefined ? {} : { source }),
    }
}

/**
 * Converts a binding's result; absent optional fields stay absent. `locate`
 * adds the JSX source of each warning's and diagnostic's node.
 */
export const toRenderResult = (
    result: BackendRenderResult,
    locate?: SourceLocator,
): RenderResult => ({
    pdf: pdfBytes(result.pdf),
    pageCount: result.pageCount,
    warnings:
        result.warnings.length === 0
            ? (result.warnings as [])
            : result.warnings.map((warning) => toWarning(warning, locate)),
    diagnostics:
        result.diagnostics.length === 0
            ? (result.diagnostics as [])
            : result.diagnostics.map((diagnostic) =>
                  toDiagnostic(diagnostic, locate),
              ),
    imageDiagnostics:
        result.imageDiagnostics?.map((image) =>
            toImageDiagnostic(image, locate),
        ) ?? [],
})
