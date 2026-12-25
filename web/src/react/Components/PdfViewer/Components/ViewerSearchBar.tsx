/** @jsxImportSource react */
import { memo, useEffect, type ReactElement } from 'react'
import type { ViewerSearchBarProps } from '../Types/viewer.types.ts'
import { isComposing, targetValue } from '../viewer-commands.ts'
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
    const { focus } = search
    useEffect(() => focus(), [focus])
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
