import { createContext, useContext, useMemo } from 'react'
import type { PdfViewerAppearance } from '../Types/viewer.ts'

export const PdfViewerContext =
    /*#__PURE__*/ createContext<PdfViewerAppearance>({})

/** Replaces single entries of what a viewer inherits. */
function merge<Entries extends object>(
    inherited: Entries | undefined,
    local: Entries | undefined,
): Entries | undefined {
    if (!inherited || !local) return local ?? inherited
    const changed = Object.entries(local).filter(
        ([, value]) => value !== undefined,
    )
    return { ...inherited, ...Object.fromEntries(changed) }
}

export function usePdfViewerAppearance({
    classNames,
    theme,
    unstyled,
    language,
}: PdfViewerAppearance): PdfViewerAppearance {
    const parent = useContext(PdfViewerContext)
    const classes = useMemo(
        () => merge(parent.classNames, classNames),
        [parent.classNames, classNames],
    )
    // With a locale it is a language of its own, whose missing texts are
    // English instead of those of the inherited one.
    const texts = useMemo(
        () => (language?.locale ? language : merge(parent.language, language)),
        [parent.language, language],
    )
    const resolvedTheme = theme ?? parent.theme
    const resolvedUnstyled = unstyled ?? parent.unstyled
    return useMemo(
        () => ({
            classNames: classes,
            theme: resolvedTheme,
            unstyled: resolvedUnstyled,
            language: texts,
        }),
        [classes, resolvedTheme, resolvedUnstyled, texts],
    )
}
