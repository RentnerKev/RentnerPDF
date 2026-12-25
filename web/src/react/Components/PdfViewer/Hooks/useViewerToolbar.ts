import { useMemo } from 'react'
import type { ViewerText } from '../Types/viewer-language.types.ts'

/** The options of the selects, the same objects until their texts change. */
export function useViewerToolbar(text: ViewerText) {
    const [pageModes, themes] = useMemo(
        () => [
            [
                { value: 'single', label: text('singlePage', 'Single page') },
                {
                    value: 'spread',
                    label: text('pageSpread', 'Two-page spread'),
                },
            ],
            [
                { value: 'auto', label: text('themeAuto', 'Auto') },
                { value: 'light', label: text('themeLight', 'Light') },
                { value: 'dark', label: text('themeDark', 'Dark') },
            ],
        ],
        [text],
    )
    return { state: { pageModes, themes } }
}
