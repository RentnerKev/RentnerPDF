/** @jsxImportSource react */
import type { CSSProperties, ReactElement } from 'react'
import { usePdfViewerPage } from './Hooks/usePdfViewerPage.ts'
import type { PdfViewerPageProps } from './Types/viewer.ts'

const sheet: CSSProperties = {
    position: 'absolute',
    left: '50%',
    transform: 'translateX(-50%)',
    background: '#fff',
    boxShadow: '0 1px 5px #17203330',
    overflow: 'hidden',
    display: 'grid',
    placeItems: 'center',
}

const status: CSSProperties = {
    position: 'absolute',
    padding: 8,
    textAlign: 'center',
    color: '#475569',
}

export function PdfViewerPage(props: PdfViewerPageProps): ReactElement {
    const { state, refs } = usePdfViewerPage(props)
    const { index, top, width, height } = props.page
    const number = index + 1
    return (
        <div data-page-number={number} style={{ ...sheet, top, width, height }}>
            <canvas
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
            {state.failed ? (
                <span role="alert" style={status}>
                    Could not render page {number}.
                </span>
            ) : !state.painted ? (
                <span role="status" style={status}>
                    Rendering PDF…
                </span>
            ) : null}
        </div>
    )
}
