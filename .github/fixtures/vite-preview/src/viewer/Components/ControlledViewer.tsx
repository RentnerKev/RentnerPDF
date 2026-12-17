import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'
import { useState, type CSSProperties } from 'react'

/** An app with its own controls next to the toolbar of the viewer. */
export function ControlledViewer({
    source,
    style,
}: {
    readonly source: PdfSource
    readonly style: CSSProperties
}) {
    const [page, setPage] = useState(2)
    const [scale, setScale] = useState(1)
    const [searchQuery, setSearchQuery] = useState('')
    const [reports, setReports] = useState(0)
    const handlePageChange = (next: number) => {
        setPage(next)
        setReports((count) => count + 1)
    }
    return (
        <>
            <nav aria-label="Chapters">
                <button type="button" onClick={() => setPage(1)}>
                    Cover
                </button>
                <button type="button" onClick={() => setPage(4)}>
                    Signatures
                </button>
                <button type="button" onClick={() => setPage(99)}>
                    Page 99
                </button>
                <button type="button" onClick={() => setScale(1)}>
                    Actual size
                </button>
                <input
                    type="search"
                    aria-label="Find from the app"
                    value={searchQuery}
                    onChange={(event) => setSearchQuery(event.target.value)}
                />
                <output data-testid="app-page">{page}</output>
                <output data-testid="app-zoom">
                    {Math.round(scale * 100)}%
                </output>
                <output data-testid="app-reports">{reports}</output>
            </nav>
            <PdfViewer
                source={source}
                page={page}
                onPageChange={handlePageChange}
                scale={scale}
                onScaleChange={setScale}
                searchQuery={searchQuery}
                onSearchQueryChange={setSearchQuery}
                style={style}
            />
        </>
    )
}
