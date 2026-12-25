/** @jsxImportSource react */
import {
    memo,
    type CSSProperties,
    type KeyboardEvent,
    type ReactElement,
} from 'react'
import type { PdfComment } from '../../../../viewer/core.ts'
import type {
    ViewerCommentsProps,
    ViewerMarksProps,
} from '../Types/viewer.types.ts'
import { commentSize, markColor } from '../viewer-annotations.ts'

// One layer blends all marks with the page, so that their overlaps do not
// get darker. The exported file does the same.
const markLayer: CSSProperties = {
    position: 'absolute',
    inset: 0,
    mixBlendMode: 'multiply',
    pointerEvents: 'none',
}

/** The marks, below the text so that it stays selectable. */
export const ViewerMarks = memo(function ViewerMarks({
    part,
    items,
    scale,
}: ViewerMarksProps): ReactElement {
    return (
        <div style={markLayer}>
            {items.flatMap(({ id, annotation }) =>
                annotation.type === 'highlight'
                    ? annotation.boxes.map((box, index) => (
                          <div
                              key={`${id}:${index}`}
                              {...part('mark')}
                              style={{
                                  position: 'absolute',
                                  left: box.x * scale,
                                  top: box.y * scale,
                                  width: box.width * scale,
                                  height: box.height * scale,
                                  transformOrigin: 'left top',
                                  transform: `rotate(${box.angle ?? 0}deg)`,
                                  backgroundColor: markColor,
                                  forcedColorAdjust: 'none',
                              }}
                          />
                      ))
                    : [],
            )}
        </div>
    )
})

const steps: Readonly<Record<string, readonly [number, number]>> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
}

/** The comments above everything else on the page, and the place for more. */
export const ViewerComments = memo(function ViewerComments({
    part,
    items,
    scale,
    index,
    rotation,
    isPlacing,
    handler,
}: ViewerCommentsProps): ReactElement {
    const size = commentSize * scale
    const handleKey = (
        event: KeyboardEvent,
        id: number,
        { x, y }: PdfComment,
    ) => {
        if (event.ctrlKey || event.metaKey || event.altKey) return
        const step = steps[event.key]
        if (step) {
            // The arrow keys follow the page as it is on the screen.
            const radians = (-rotation * Math.PI) / 180
            const length = event.shiftKey ? 20 : 4
            const [right, down] = step
            handler.handleMove(
                id,
                x +
                    length *
                        (right * Math.cos(radians) - down * Math.sin(radians)),
                y +
                    length *
                        (right * Math.sin(radians) + down * Math.cos(radians)),
            )
        } else if (event.key === 'Delete') {
            // The marker goes, so the focus returns to the pages.
            const marker = event.currentTarget as unknown as {
                closest(selector: string): { focus(): void } | null
            }
            marker.closest('[role="region"]')?.focus()
            handler.handleRemove(id)
        } else return
        event.preventDefault()
    }
    return (
        <>
            {items.map(({ id, annotation }) =>
                annotation.type === 'comment' ? (
                    <button
                        key={id}
                        type="button"
                        {...part('commentMarker')}
                        aria-label={
                            annotation.text
                                ? part.text(
                                      'pageComment',
                                      `Comment: ${annotation.text}`,
                                      annotation.text,
                                  )
                                : part.text(
                                      'emptyComment',
                                      'Comment: no text yet',
                                  )
                        }
                        aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Delete"
                        title={annotation.text || undefined}
                        style={{
                            position: 'absolute',
                            left: annotation.x * scale,
                            top: annotation.y * scale,
                            width: size,
                            height: size,
                            padding: 0,
                            border: 0,
                            background: 'none',
                            cursor: 'pointer',
                            transform: `rotate(${-rotation}deg)`,
                        }}
                        onClick={() => handler.handleShow(id)}
                        onKeyDown={(event) => handleKey(event, id, annotation)}
                    >
                        <svg
                            viewBox="0 0 20 20"
                            width={size}
                            height={size}
                            aria-hidden="true"
                            fill={markColor}
                            stroke="rgb(64 51 0)"
                            strokeLinejoin="round"
                            strokeLinecap="round"
                            style={{ display: 'block' }}
                        >
                            <path d="M1.5 14.5H5v4l4.5-4h9v-13h-17zM5 5.5h10M5 10h10" />
                        </svg>
                    </button>
                ) : null,
            )}
            {isPlacing && (
                <div
                    {...part('commentPlace')}
                    style={{
                        position: 'absolute',
                        inset: 0,
                        cursor: 'crosshair',
                    }}
                    onClick={(event) => {
                        // Relative to the page, however the viewer turns it.
                        const { offsetX, offsetY } =
                            event.nativeEvent as unknown as {
                                readonly offsetX: number
                                readonly offsetY: number
                            }
                        handler.handlePlace(
                            index,
                            (offsetX - size / 2) / scale,
                            (offsetY - size / 2) / scale,
                        )
                    }}
                />
            )}
        </>
    )
})
