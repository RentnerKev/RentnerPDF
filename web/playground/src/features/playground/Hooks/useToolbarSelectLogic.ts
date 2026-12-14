import { useState } from 'react'
import type {
    ToolbarSelectLogicResult,
    ToolbarSelectProps,
} from '../Types/playground.ts'

export function useToolbarSelectLogic({
    label,
    value,
    options,
    part,
}: ToolbarSelectProps): ToolbarSelectLogicResult {
    // Keep the popup in the viewer's theme and inside its fullscreen subtree.
    const [container, setContainer] = useState<HTMLDivElement | null>(null)
    const selected = options.find((option) => option.value === value)
    return {
        state: {
            container,
            compact: part !== undefined,
            title: selected ? `${label}: ${selected.label}` : label,
        },
        setter: { setContainer },
    }
}
