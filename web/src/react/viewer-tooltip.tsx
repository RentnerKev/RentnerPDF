/** @jsxImportSource react */
import { cloneElement, type ReactElement, type ReactNode } from 'react'
import type { PdfViewerPart, PdfViewerToolbarIcons } from './Types/viewer.ts'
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

type ButtonPart = keyof PdfViewerToolbarIcons & PdfViewerPart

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
        text: ReactNode,
        compact = false,
        expanded?: boolean,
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
                aria-label={label}
                aria-keyshortcuts={shortcut}
                aria-expanded={expanded}
                onClick={onClick}
            >
                {icons?.[action] ?? text}
            </button>,
            nativeTitle,
        )
}
