/** @jsxImportSource react */
import type { CSSProperties, ReactElement } from 'react'
import { useViewerSelect } from '../Hooks/useViewerSelect.ts'
import type { ViewerSelectProps } from '../Types/viewer.types.ts'
import { withTooltip } from '../viewer-tooltip.tsx'

const menu = {
    position: 'fixed',
    inset: 'auto',
    margin: 0,
    boxSizing: 'border-box',
    zIndex: 10,
} satisfies CSSProperties

/** A select whose menu takes the styles of the viewer and of an application. */
export function ViewerSelect({
    part,
    select,
}: ViewerSelectProps): ReactElement {
    const { label, options } = select
    const { state, handler, refs } = useViewerSelect(select)
    const { active, selected, id } = state
    const isOpen = active !== undefined
    // The button keeps its width when the choice changes.
    const width = Math.max(...options.map((option) => option.label.length))
    return (
        <>
            {withTooltip(
                part,
                <button
                    type="button"
                    role="combobox"
                    aria-label={label}
                    aria-haspopup="listbox"
                    aria-expanded={isOpen}
                    aria-controls={isOpen ? id : undefined}
                    aria-activedescendant={isOpen ? id + active : undefined}
                    {...part('input', 'select', select.part)}
                    style={
                        {
                            '--pdf-viewer-select-width': `${width}ch`,
                        } as CSSProperties
                    }
                    ref={refs.trigger}
                    onClick={handler.handleTrigger}
                    onKeyDown={handler.handleKey}
                    onBlur={handler.handleClose}
                >
                    {options[selected]?.label}
                </button>,
            )}
            {isOpen && (
                <div
                    id={id}
                    role="listbox"
                    aria-label={label}
                    popover="manual"
                    {...part('selectMenu')}
                    style={menu}
                    ref={refs.menu}
                    onMouseDown={handler.handleMenuPress}
                >
                    {options.map((option, index) => (
                        <div
                            key={option.value}
                            id={id + index}
                            role="option"
                            aria-selected={index === selected}
                            data-active={index === active || undefined}
                            {...part('selectOption')}
                            onMouseMove={() => handler.handleActive(index)}
                            onClick={() => handler.handleChoose(index)}
                        >
                            {option.label}
                        </div>
                    ))}
                </div>
            )}
        </>
    )
}
