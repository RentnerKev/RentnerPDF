import type {
    NativeRenderResult,
    NativeWarning,
} from '../native/binding.generated.js'
import type { SourceLocator } from './Types/errors.ts'
import type {
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
} from './Types/render-result.ts'

const warningCodes: ReadonlySet<string> = new Set<RentnerPdfWarningCode>([
    'UNKNOWN_CLASS',
    'INVALID_VALUE',
    'UNSUPPORTED_CLASS',
    'IGNORED_VARIANT',
    'NO_EFFECT',
])

const isWarningCode = (value: string): value is RentnerPdfWarningCode =>
    warningCodes.has(value)

const toWarning = (
    { code, message, path, class: className, suggestion }: NativeWarning,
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
        ...(className === undefined ? {} : { class: className }),
        ...(suggestion === undefined ? {} : { suggestion }),
        ...(source === undefined ? {} : { source }),
    }
}

/**
 * Converts the binding's result; absent optional fields stay absent. `locate`
 * adds the JSX source of each warning's node.
 */
export const toRenderResult = (
    native: NativeRenderResult,
    locate?: SourceLocator,
): RenderResult => ({
    pdf: native.pdf,
    pageCount: native.pageCount,
    warnings: native.warnings.map((warning) => toWarning(warning, locate)),
})
