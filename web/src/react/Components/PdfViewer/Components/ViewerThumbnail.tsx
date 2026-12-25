/** @jsxImportSource react */
import type { CSSProperties, ReactElement } from 'react'
import type { PdfPageSize, PdfViewerDocument } from '../../../../viewer/core.ts'
import { useViewerThumbnail } from '../Hooks/useViewerThumbnail.ts'
import type { ViewerRotation } from '../Types/viewer.types.ts'
import { thumbnailRowHeight } from '../viewer-layout.ts'
import type { ViewerPart } from '../viewer-styles.ts'

const thumbnailSize = 100
const boxStyle: CSSProperties = {
    display: 'grid',
    placeItems: 'center',
    width: thumbnailSize,
    height: thumbnailSize,
}

export const thumbnailScroll: CSSProperties = {
    minHeight: 0,
    overflow: 'auto',
    flex: '1 1 0%',
}

/** Places a thumbnail and its label in a virtual list. */
export function thumbnailRow(position: number): CSSProperties {
    return {
        position: 'absolute',
        top: position * thumbnailRowHeight,
        width: '100%',
        height: thumbnailRowHeight,
        display: 'grid',
        gridTemplateRows: `${thumbnailSize}px auto`,
        justifyItems: 'center',
        alignContent: 'center',
    }
}

export function ViewerThumbnail({
    part,
    document,
    size,
    index,
    rotation,
    ratio,
}: {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly size: PdfPageSize
    readonly index: number
    readonly rotation: ViewerRotation
    readonly ratio: number
}): ReactElement {
    const scale = Math.min(1, thumbnailSize / Math.max(size.width, size.height))
    const canvas = useViewerThumbnail(document, index, scale * ratio)
    return (
        <div style={boxStyle}>
            <canvas
                {...part('thumbnailCanvas')}
                aria-hidden="true"
                ref={canvas}
                width={0}
                height={0}
                style={{
                    width: size.width * scale,
                    height: size.height * scale,
                    transform: `rotate(${rotation}deg)`,
                }}
            />
        </div>
    )
}
