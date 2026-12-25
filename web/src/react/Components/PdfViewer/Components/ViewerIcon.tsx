/** @jsxImportSource react */
import type { CSSProperties, ReactElement } from 'react'

const paths = {
    left: 'm10 4-4 4 4 4',
    right: 'm6 4 4 4-4 4',
    down: 'm4 6 4 4 4-4',
    minus: 'M3.5 8h9',
    plus: 'M3.5 8h9M8 3.5v9',
    arrowUp: 'M8 13V3M4 7l4-4 4 4',
    arrowDown: 'M8 3v10M4 9l4 4 4-4',
    rotate: 'M13 8a5 5 0 1 1-1.46-3.54L13 6M13 3v3h-3',
    close: 'm4 4 8 8M12 4l-8 8',
}

// In the middle of its button, also in an unstyled viewer.
const style = { display: 'block', margin: 'auto' } satisfies CSSProperties

/** Drawn, because the font decides where a character like ‹ sits. */
export function ViewerIcon({
    name,
}: {
    readonly name: keyof typeof paths
}): ReactElement {
    return (
        <svg
            width={16}
            height={16}
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth={1.5}
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
            style={style}
        >
            <path d={paths[name]} />
        </svg>
    )
}
