import { useEffect, useState } from 'react'
import { useLatest } from '../../../Hooks/useLatest.ts'
import type { PdfViewerProps } from '../Types/viewer.types.ts'
import { normalizeViewerScale, viewerFitLimit } from '../viewer-layout.ts'

/** The chosen zoom: the app's `scale`, or the viewer's own without one. */
export function useViewerScale({
    initialScale,
    scale,
    onScaleChange,
}: Pick<PdfViewerProps, 'initialScale' | 'scale' | 'onScaleChange'>) {
    const [ownScale, setOwnScale] = useState(() =>
        typeof initialScale === 'number'
            ? normalizeViewerScale(initialScale)
            : undefined,
    )
    const [fitLimit] = useState(() => viewerFitLimit(initialScale))
    const selectedScale =
        scale === undefined ? ownScale : normalizeViewerScale(scale)
    const report = useLatest(onScaleChange)

    useEffect(() => {
        // The app learns which zoom it gets for a value out of bounds.
        if (
            scale !== undefined &&
            selectedScale !== undefined &&
            scale !== selectedScale
        )
            report.current?.(selectedScale)
    }, [scale, selectedScale, report])

    return { state: { selectedScale, fitLimit }, setter: { setOwnScale } }
}
