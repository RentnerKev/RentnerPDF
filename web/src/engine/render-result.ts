import { arrayBufferBytes } from './array-buffer-bytes.ts'
import type {
    BackendImageDiagnostic,
    BackendRenderResult,
    BackendWarning,
    BackendWrapDiagnostic,
} from './Types/backend.types.ts'
import type { SourceLocator } from './Types/errors.types.ts'
import type {
    ImageDiagnostic,
    ImageEmbedding,
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
    WrapDiagnostic,
    WrapReason,
} from './Types/render-result.types.ts'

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
        'UNREGISTERED_FONT',
        'UNKNOWN_PROPERTY',
        'UNKNOWN_OPTION',
        'UNSUPPORTED_SVG_FEATURE',
        'DEBUG_LAYOUT',
    ])

export function isWarningCode(value: string): value is RentnerPdfWarningCode {
    return warningCodes.has(value)
}

/** Converts a binding's warning; `locate` adds the JSX source of its node. */
export function toWarning(
    { code, message, path, className, suggestion }: BackendWarning,
    locate: SourceLocator | undefined,
): RenderWarning {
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

function isWrapReason(value: string): value is WrapReason {
    return wrapReasons.has(value)
}

function toDiagnostic(
    { pageIndex, path, reason, message }: BackendWrapDiagnostic,
    locate: SourceLocator | undefined,
): WrapDiagnostic {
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

/** `result` with the warnings about the call that asked for it. */
export function withWarnings(
    result: RenderResult,
    warnings: readonly RenderWarning[],
): RenderResult {
    return warnings.length === 0
        ? result
        : { ...result, warnings: [...warnings, ...result.warnings] }
}

const imageEmbeddings: ReadonlySet<string> =
    /* @__PURE__ */ new Set<ImageEmbedding>([
        'jpeg-pass-through',
        'png-pass-through',
        'decoded',
    ])

function isImageEmbedding(value: string): value is ImageEmbedding {
    return imageEmbeddings.has(value)
}

function toImageDiagnostic(
    { embedding, ...image }: BackendImageDiagnostic,
    locate: SourceLocator | undefined,
): ImageDiagnostic {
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
 * adds the JSX source of each warning's and diagnostic's node. `found` are
 * the warnings from before the engine.
 */
export function toRenderResult(
    result: BackendRenderResult,
    found: readonly RenderWarning[],
    locate?: SourceLocator,
): RenderResult {
    return {
        pdf: arrayBufferBytes(result.pdf),
        pageCount: result.pageCount,
        warnings: [
            ...found,
            ...result.warnings.map((warning) => toWarning(warning, locate)),
        ],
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
    }
}
