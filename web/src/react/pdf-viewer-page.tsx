/** @jsxImportSource react */
import type { CSSProperties, ReactElement } from 'react'
import { usePdfViewerPage } from './Hooks/usePdfViewerPage.ts'
import { ViewerPageLayer } from './viewer-page-layer.tsx'
import type { PdfViewerPageProps } from './Types/viewer.ts'

const sheet: CSSProperties = {
    position: 'absolute',
    transform: 'translateX(-50%)',
    overflow: 'hidden',
    display: 'grid',
    placeItems: 'center',
}

const status: CSSProperties = {
    position: 'absolute',
}

export function PdfViewerPage(props: PdfViewerPageProps): ReactElement {
    const { state, refs } = usePdfViewerPage(props)
    const { index, top, width, height } = props.page
    const number = index + 1
    const swapped = props.rotation % 180 !== 0
    const sheetWidth = swapped ? height : width
    const sheetHeight = swapped ? width : height
    return (
        <div
            {...props.part('page')}
            data-page-number={number}
            style={{
                ...sheet,
                top,
                width,
                height,
                left: `calc(50% + ${props.page.centerOffset}px)`,
            }}
        >
            <div
                style={{
                    position: 'absolute',
                    width: sheetWidth,
                    height: sheetHeight,
                    left: '50%',
                    top: '50%',
                    transform:
                        'translate(-50%, -50%) rotate(' +
                        props.rotation +
                        'deg)',
                }}
            >
                <canvas
                    {...props.part('canvas')}
                    ref={refs.canvas}
                    aria-label={`Page ${number}`}
                    aria-hidden={!state.painted}
                    role="img"
                    width={0}
                    height={0}
                    style={{
                        display: 'block',
                        width: '100%',
                        height: '100%',
                        visibility: state.painted ? 'visible' : 'hidden',
                    }}
                />
                {state.painted && (
                    <ViewerPageLayer
                        {...props}
                        scale={
                            sheetWidth / props.document.getPageSize(index).width
                        }
                    />
                )}
            </div>
            {state.failed ? (
                <span
                    role="alert"
                    {...props.part('pageMessage', 'error')}
                    style={status}
                >
                    Could not render page {number}.
                </span>
            ) : !state.painted ? (
                <span
                    role="status"
                    {...props.part('pageMessage', 'loading')}
                    style={status}
                >
                    Rendering PDF…
                </span>
            ) : null}
        </div>
    )
}
