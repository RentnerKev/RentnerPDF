/** @jsxImportSource react */
import { cloneElement, type ReactElement } from 'react'
import type {
    PdfViewerPart,
    PdfViewerToolbarIcons,
} from './Types/viewer.types.ts'
import type { ViewerPart } from './viewer-styles.ts'

interface TriggerProps {
    'aria-label': string
    'aria-keyshortcuts'?: string
    disabled?: boolean
    title?: string
}

export function withTooltip(
    { tooltip: Tooltip }: ViewerPart,
    children: ReactElement<TriggerProps>,
    nativeTitle = true,
) {
    const {
        'aria-label': label,
        'aria-keyshortcuts': shortcut,
        disabled,
    } = children.props
    if (!Tooltip)
        return nativeTitle ? cloneElement(children, { title: label }) : children
    return (
        <Tooltip
            key={children.key ?? undefined}
            label={label}
            shortcut={shortcut}
            disabled={disabled}
        >
            {children}
        </Tooltip>
    )
}

/** Not those that name a file or a page. */
type ButtonPart = Exclude<
    keyof PdfViewerToolbarIcons & PdfViewerPart,
    `${string}FileButton` | `moveFile${string}` | 'removeAnnotationButton'
>
/** The buttons whose visible text says less than their accessible name. */
type LabelledButton = 'searchButton'

export function viewerButtons(
    part: ViewerPart,
    icons: PdfViewerToolbarIcons | undefined,
    nativeTitle = true,
) {
    return (
        action: ButtonPart,
        label: string,
        shortcut: string,
        disabled: boolean,
        onClick: () => void,
        content: string | ReactElement,
        compact = false,
        expanded?: boolean,
        // The texts of a button that does something else at the moment.
        key: ButtonPart | 'exitFullscreenButton' | 'clearPagesButton' = action,
    ) =>
        withTooltip(
            part,
            <button
                key={action}
                type="button"
                {...(compact
                    ? part('button', 'compactButton', action)
                    : part('button', action))}
                disabled={disabled}
                aria-label={part.text(key, label)}
                aria-keyshortcuts={shortcut}
                aria-expanded={expanded}
                onClick={onClick}
            >
                {icons?.[action] ??
                    (typeof content === 'string'
                        ? part.text(`${key as LabelledButton}Text`, content)
                        : content)}
            </button>,
            nativeTitle,
        )
}
