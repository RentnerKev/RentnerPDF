/** @jsxImportSource react */
import { memo, type CSSProperties, type ReactElement } from 'react'
import { usePdfViewerPage } from '../Hooks/usePdfViewerPage.ts'
import { samePlacement } from '../Hooks/useViewerViewport.ts'
import { viewerSheetTransform } from '../viewer-layout.ts'
import { ViewerPageLayer } from './ViewerPageLayer.tsx'
import type { PdfViewerPageProps } from '../Types/viewer.types.ts'

// No transform moves the page by part of a pixel: the browser places the
// canvas on whole device pixels and shows it without resampling.
const sheet: CSSProperties = {
    position: 'absolute',
    overflow: 'hidden',
    display: 'grid',
    placeItems: 'center',
}

const status: CSSProperties = {
    position: 'absolute',
}

function arePagePropsEqual(
    previous: PdfViewerPageProps,
    next: PdfViewerPageProps,
): boolean {
    return (
        previous.part === next.part &&
        previous.document === next.document &&
        previous.session === next.session &&
        previous.Overlay === next.Overlay &&
        previous.rotation === next.rotation &&
        previous.goToPage === next.goToPage &&
        previous.matches === next.matches &&
        previous.activeMatch === next.activeMatch &&
        previous.formValues === next.formValues &&
        previous.onFormChange === next.onFormChange &&
        previous.annotations === next.annotations &&
        previous.isPlacing === next.isPlacing &&
        previous.annotationHandler === next.annotationHandler &&
        previous.onError === next.onError &&
        samePlacement(previous.page, next.page)
    )
}

export const PdfViewerPage = memo(function PdfViewerPage(
    props: PdfViewerPageProps,
): ReactElement {
    const { state, refs } = usePdfViewerPage(props)
    const { text } = props.part
    const { index, top, width, height, scale } = props.page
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
                left: `calc(50% + ${props.page.centerOffset - width / 2}px)`,
            }}
        >
            {/* The opaque canvas covers this message in the frame of its first paint. */}
            {state.failed ? (
                <span
                    role="alert"
                    {...props.part('pageMessage', 'error')}
                    style={status}
                >
                    {text(
                        'pageFailed',
                        `Could not render page ${number}.`,
                        number,
                    )}
                </span>
            ) : !state.painted ? (
                <span
                    role="status"
                    {...props.part('pageMessage', 'loading')}
                    style={status}
                >
                    {text('pageLoading', 'Rendering PDF…')}
                </span>
            ) : null}
            <div
                style={{
                    position: 'absolute',
                    width: sheetWidth,
                    height: sheetHeight,
                    left: 0,
                    top: 0,
                    transformOrigin: '0 0',
                    transform: viewerSheetTransform(
                        props.rotation,
                        width,
                        height,
                    ),
                }}
            >
                <canvas
                    {...props.part('canvas')}
                    ref={refs.canvas}
                    aria-label={text('page', `Page ${number}`, number)}
                    aria-hidden={!state.painted}
                    role="img"
                    width={0}
                    height={0}
                    style={{
                        display: 'block',
                        width: '100%',
                        height: '100%',
                    }}
                />
                {state.painted && (
                    <ViewerPageLayer
                        part={props.part}
                        document={props.document}
                        session={props.session}
                        Overlay={props.Overlay}
                        rotation={props.rotation}
                        index={index}
                        scale={scale}
                        matches={props.matches}
                        activeMatch={props.activeMatch}
                        formValues={props.formValues}
                        onFormChange={props.onFormChange}
                        annotationTools={props.annotationTools}
                        annotations={props.annotations}
                        isPlacing={props.isPlacing}
                        annotationHandler={props.annotationHandler}
                        goToPage={props.goToPage}
                        onError={props.onError}
                    />
                )}
            </div>
        </div>
    )
}, arePagePropsEqual)
