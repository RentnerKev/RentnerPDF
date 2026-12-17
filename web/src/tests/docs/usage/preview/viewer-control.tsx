/** @jsxImportSource react */
// Snippet of docs/usage.md: page, zoom and search of the viewer from an app.
// #region viewer-control
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'
import { useState } from 'react'

export function ContractReader({ source }: { source: PdfSource }) {
    const [page, setPage] = useState(1)
    const [scale, setScale] = useState(1)
    const [searchQuery, setSearchQuery] = useState('')
    return (
        <section className="flex h-full flex-col">
            <nav className="flex gap-2" aria-label="Contract">
                <button type="button" onClick={() => setPage(1)}>
                    Summary
                </button>
                <button type="button" onClick={() => setPage(4)}>
                    Signatures
                </button>
                <button type="button" onClick={() => setScale(1)}>
                    Actual size
                </button>
                <button
                    type="button"
                    onClick={() => setSearchQuery('notice period')}
                >
                    Notice periods
                </button>
                <output>
                    Page {page} at {Math.round(scale * 100)} %
                </output>
            </nav>
            <PdfViewer
                source={source}
                page={page}
                onPageChange={setPage}
                scale={scale}
                onScaleChange={setScale}
                searchQuery={searchQuery}
                onSearchQueryChange={setSearchQuery}
                className="min-h-0 flex-1"
            />
        </section>
    )
}
// #endregion viewer-control
