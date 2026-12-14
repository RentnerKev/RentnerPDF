/** @jsxImportSource react */
import type { PdfViewerTooltipProps } from '@rentnerkev/pdf/viewer'
import { CustomTooltip } from '@rentnerkev/tooltips'
import { cloneElement } from 'react'

export function ActionTooltip({
    children,
    label,
    shortcut,
    disabled,
}: PdfViewerTooltipProps) {
    const key =
        shortcut === '='
            ? '+'
            : shortcut?.split(' ')[0]?.replace('Control+', 'Ctrl+')
    const content = key ? (
        <span className="flex items-center gap-2">
            {label}
            <kbd className="rounded border border-white/20 bg-white/10 px-1.5 font-sans text-[11px] leading-4 text-gray-100">
                {key}
            </kbd>
        </span>
    ) : (
        label
    )

    return (
        <CustomTooltip
            disabledTrigger={disabled}
            content={content}
            disableHoverableContent={children.type === 'button'}
        >
            {/* The focusable disabled wrapper already exposes the button's name and role. */}
            {disabled
                ? cloneElement(children, { 'aria-hidden': true })
                : children}
        </CustomTooltip>
    )
}
