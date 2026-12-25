import { useRef, useState } from 'react'
import type {
    ToolbarSelectLogicResult,
    ToolbarSelectProps,
} from '../Types/playground.types.ts'

export function useToolbarSelectLogic({
    label,
    value,
    options,
    part,
}: ToolbarSelectProps): ToolbarSelectLogicResult {
    // Keep the popup in the viewer's theme and inside its fullscreen subtree.
    const [container, setContainer] = useState<HTMLDivElement | null>(null)
    const trigger = useRef<HTMLButtonElement>(null)
    const [tooltipOpen, setTooltipOpen] = useState(false)
    const selected = options.find((option) => option.value === value)
    function handleTooltipOpen(open: boolean) {
        // Focus and pointer events from the listbox bubble through the portal.
        setTooltipOpen(
            open && trigger.current?.getAttribute('aria-expanded') === 'false',
        )
    }
    return {
        state: {
            container,
            compact: part !== undefined,
            tooltip: selected ? `${label} · ${selected.label}` : label,
            tooltipOpen,
        },
        refs: { trigger },
        handler: { handleTooltipOpen },
        setter: { setContainer },
    }
}
