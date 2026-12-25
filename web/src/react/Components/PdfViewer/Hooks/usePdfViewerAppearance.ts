import { createContext, useContext, useMemo } from 'react'
import type { PdfViewerAppearance } from '../Types/viewer.types.ts'

export const PdfViewerContext =
    /*#__PURE__*/ createContext<PdfViewerAppearance>({})

function defined(entries: object): Record<string, unknown> {
    return Object.fromEntries(
        Object.entries(entries).filter(([, value]) => value !== undefined),
    )
}

/**
 * Replaces single entries of what a viewer inherits. A table in it, such as
 * the names of the units, can replace single ones of its own.
 */
function merge<Entries extends object>(
    inherited: Entries | undefined,
    local: Entries | undefined,
): Entries | undefined {
    if (!inherited || !local) return local ?? inherited
    const changed = defined(local)
    for (const [key, value] of Object.entries(changed))
        if (value && typeof value === 'object')
            changed[key] = {
                ...(inherited as Record<string, object>)[key],
                ...defined(value),
            }
    return { ...inherited, ...changed }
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
        () =>
            language?.locale === undefined
                ? merge(parent.language, language)
                : language,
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
