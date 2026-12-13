import { createContext, useContext, useMemo } from 'react'
import type {
    PdfViewerAppearance,
    PdfViewerClassNames,
} from '../Types/viewer.ts'

export const PdfViewerContext =
    /*#__PURE__*/ createContext<PdfViewerAppearance>({})

function mergeClasses(
    inherited: PdfViewerClassNames | undefined,
    local: PdfViewerClassNames | undefined,
): PdfViewerClassNames | undefined {
    if (!inherited || !local) return local ?? inherited
    const merged: Record<string, string> = { ...inherited }
    for (const [part, value] of Object.entries(local)) {
        if (value !== undefined) merged[part] = value
    }
    return merged
}

export function usePdfViewerAppearance({
    classNames,
    theme,
    unstyled,
}: PdfViewerAppearance): PdfViewerAppearance {
    const parent = useContext(PdfViewerContext)
    const classes = useMemo(
        () => mergeClasses(parent.classNames, classNames),
        [parent.classNames, classNames],
    )
    const resolvedTheme = theme ?? parent.theme
    const resolvedUnstyled = unstyled ?? parent.unstyled
    return useMemo(
        () => ({
            classNames: classes,
            theme: resolvedTheme,
            unstyled: resolvedUnstyled,
        }),
        [classes, resolvedTheme, resolvedUnstyled],
    )
}
