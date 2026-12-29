import { useEffect, useState } from 'react'
import type { PdfInitialView } from '../../../../viewer/core.ts'
import { useLatest } from '../../../Hooks/useLatest.ts'
import type { PdfViewerProps, ViewerFit } from '../Types/viewer.types.ts'
import { normalizeViewerScale } from '../viewer-layout.ts'

function fixedScale(zoom: number | ViewerFit | undefined) {
    return typeof zoom === 'number' ? normalizeViewerScale(zoom) : undefined
}

function fittedScale(zoom: number | ViewerFit | undefined) {
    return typeof zoom === 'number' ? undefined : zoom
}

/** The chosen zoom: the app's `scale`, or the viewer's own without one. */
export function useViewerScale({
    initialScale,
    scale,
    onScaleChange,
}: Pick<PdfViewerProps, 'initialScale' | 'scale' | 'onScaleChange'>) {
    const [ownScale, setOwnScale] = useState(() => fixedScale(initialScale))
    const [fit, setFit] = useState(() => fittedScale(initialScale))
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

    /** The zoom a document asks for, where the app has no other wish. */
    function followZoom(zoom: PdfInitialView['zoom']) {
        const next = initialScale ?? zoom
        setOwnScale(fixedScale(next))
        setFit(fittedScale(next))
    }

    return {
        state: { selectedScale, fit },
        setter: { setOwnScale },
        handler: { followZoom },
    }
}
