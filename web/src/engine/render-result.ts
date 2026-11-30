import type {
    NativeRenderResult,
    NativeWarning,
} from '../native/binding.generated.js'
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

const toWarning = ({
    code,
    message,
    path,
    class: className,
    suggestion,
}: NativeWarning): RenderWarning => {
    if (!isWarningCode(code)) {
        throw new TypeError(`unknown warning code from the engine: ${code}`)
    }
    return {
        code,
        message,
        ...(path === undefined ? {} : { path }),
        ...(className === undefined ? {} : { class: className }),
        ...(suggestion === undefined ? {} : { suggestion }),
    }
}

/** Converts the binding's result; absent optional fields stay absent. */
export const toRenderResult = (native: NativeRenderResult): RenderResult => ({
    pdf: native.pdf,
    pageCount: native.pageCount,
    warnings: native.warnings.map(toWarning),
})
