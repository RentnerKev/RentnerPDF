/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import type { ViewerSearch } from './Hooks/useViewerSearch.ts'
import { isComposing } from './viewer-commands.ts'
import type { ViewerPart } from './viewer-styles.ts'

export const ViewerSearchBar = memo(function ViewerSearchBar({
    part,
    search,
}: {
    readonly part: ViewerPart
    readonly search: ViewerSearch
}): ReactElement {
    return (
        <div role="search" aria-label="PDF search" {...part('searchBar')}>
            <input
                ref={search.input}
                type="search"
                form=""
                aria-label="Find in document"
                placeholder="Find in document"
                maxLength={512}
                {...part('input', 'searchInput')}
                value={search.query}
                onChange={(event) =>
                    search.setQuery(
                        (event.currentTarget as unknown as { value: string })
                            .value,
                    )
                }
                onKeyDown={(event) => {
                    if (event.key === 'Enter' && !isComposing(event)) {
                        event.preventDefault()
                        event.stopPropagation()
                        if (event.shiftKey) search.previous()
                        else search.next()
                    }
                }}
            />
            <span role="status" {...part('searchStatus')}>
                {search.status}
            </span>
            <div {...part('group', 'searchActions')}>
                <button
                    type="button"
                    aria-label="Previous match"
                    {...part('button', 'previousMatchButton')}
                    disabled={!search.matches.length}
                    onClick={search.previous}
                >
                    ↑
                </button>
                <button
                    type="button"
                    aria-label="Next match"
                    {...part('button', 'nextMatchButton')}
                    disabled={!search.matches.length}
                    onClick={search.next}
                >
                    ↓
                </button>
                <button
                    type="button"
                    aria-label="Close search"
                    {...part('button', 'closeSearchButton')}
                    onClick={search.close}
                >
                    ×
                </button>
            </div>
        </div>
    )
})
