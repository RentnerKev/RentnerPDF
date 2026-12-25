import type { RenderWarning } from '../engine/Types/render-result.types.ts'
import type { ThemeWarningList } from './Types/theme.types.ts'

/**
 * Warnings one theme collects at most; the rest are summed up in a last
 * warning, so hostile CSS with many imports cannot grow the list (or make
 * spreading it throw) without bound.
 */
export const MAX_THEME_WARNINGS = 100

/** An `INVALID_THEME` warning, optionally at a stylesheet. */
function themeWarning(
    message: string,
    path: string | undefined,
): RenderWarning {
    return Object.freeze({
        code: 'INVALID_THEME' as const,
        message,
        ...(path === undefined ? {} : { path }),
    })
}

/** A list of at most [`MAX_THEME_WARNINGS`] warnings and a summary. */
export function themeWarningList(): ThemeWarningList {
    const warnings: RenderWarning[] = []
    let dropped = 0
    return {
        add: (message, path) => {
            if (warnings.length < MAX_THEME_WARNINGS) {
                warnings.push(themeWarning(message, path))
            } else {
                dropped += 1
            }
        },
        list: () =>
            Object.freeze(
                dropped === 0
                    ? [...warnings]
                    : [
                          ...warnings,
                          themeWarning(
                              `${dropped} more theme warnings are not listed`,
                              undefined,
                          ),
                      ],
            ),
    }
}
