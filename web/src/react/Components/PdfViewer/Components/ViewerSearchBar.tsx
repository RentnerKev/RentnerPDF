/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { useViewerSearchBar } from '../Hooks/useViewerSearchBar.ts'
import type { ViewerSearchBarProps } from '../Types/viewer.types.ts'
import { targetValue } from '../viewer-commands.ts'
import { ViewerIcon } from './ViewerIcon.tsx'
import { viewerButtons } from '../viewer-tooltip.tsx'

export const ViewerSearchBar = memo(function ViewerSearchBar({
    part,
    search,
    icons,
}: ViewerSearchBarProps): ReactElement {
    const button = viewerButtons(part, icons, false)
    const { text } = part
    const empty = !search.matches.length
    const label = text('searchInput', 'Find in document')
    const { handler } = useViewerSearchBar(search)
    return (
        <div
            role="search"
            aria-label={text('searchBar', 'PDF search')}
            {...part('searchBar')}
        >
            <input
                ref={search.input}
                type="search"
                form=""
                aria-label={label}
                placeholder={label}
                maxLength={512}
                {...part('input', 'searchInput')}
                value={search.query}
                onChange={(event) => search.setQuery(targetValue(event))}
                onKeyDown={handler.handleKey}
            />
            <span role="status" {...part('searchStatus')}>
                {search.status}
            </span>
            <div {...part('group', 'searchActions')}>
                {button(
                    'previousMatchButton',
                    'Previous match',
                    'Shift+F3',
                    empty,
                    search.previous,
                    <ViewerIcon name="arrowUp" />,
                )}
                {button(
                    'nextMatchButton',
                    'Next match',
                    'F3',
                    empty,
                    search.next,
                    <ViewerIcon name="arrowDown" />,
                )}
                {button(
                    'closeSearchButton',
                    'Close search',
                    'Escape',
                    false,
                    search.close,
                    <ViewerIcon name="close" />,
                )}
            </div>
        </div>
    )
})
