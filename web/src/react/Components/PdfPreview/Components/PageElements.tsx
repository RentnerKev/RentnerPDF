/** @jsxImportSource react */
import {
    createContext,
    useContext,
    type CSSProperties,
    type ReactElement,
} from 'react'
import type { PdfPageBox } from '../../../../viewer/core.ts'
import { usePageElements } from '../Hooks/usePageElements.ts'
import type { PdfPreviewElement } from '../Types/live-preview.types.ts'
import type { ViewerPageOverlayProps } from '../../PdfViewer/Types/viewer.types.ts'

/** Receives the chosen element; without it, elements are not interactive. */
export const ElementContext = /* @__PURE__ */ createContext<
    ((element: PdfPreviewElement) => void) | undefined
>(undefined)

// The text below stays selectable: clicks are matched with the elements.
const layer: CSSProperties = { pointerEvents: 'none' }

function place(box: PdfPageBox, scale: number): CSSProperties {
    return {
        position: 'absolute',
        left: box.x * scale,
        top: box.y * scale,
        width: box.width * scale,
        height: box.height * scale,
    }
}

/**
 * Makes a page's elements clickable and its checkboxes and radio buttons
 * readable. It renders with its page: a page can arrive while all of these
 * props stay the same.
 */
export function PageElements({
    part,
    ...props
}: ViewerPageOverlayProps): ReactElement {
    const { text } = part
    const onElement = useContext(ElementContext)
    const { state, handler, refs } = usePageElements(
        props,
        onElement,
        text('pageElement', 'Element'),
    )
    const { index, scale } = props
    return (
        <>
            {state.choices.map(({ name, label, type, value, ...box }, key) => (
                <span
                    // The radio buttons of a group have one name.
                    key={key}
                    role={type}
                    aria-checked={value !== ''}
                    aria-readonly="true"
                    aria-label={label || name}
                    style={{ ...layer, ...place(box, scale) }}
                />
            ))}
            <div
                ref={refs.group}
                role="group"
                aria-label={text(
                    'pageElements',
                    `Elements on page ${index + 1}`,
                    index + 1,
                )}
                hidden={state.elements.length === 0}
                style={layer}
                onKeyDown={handler.handleKey}
            >
                {state.elements.map((element, position) => (
                    <button
                        key={position}
                        type="button"
                        {...part('element')}
                        aria-label={state.labels[position]}
                        tabIndex={position === state.active ? 0 : -1}
                        style={{
                            ...place(element, scale),
                            padding: 0,
                            border: 0,
                            background: 'none',
                        }}
                        onFocus={() => handler.handleFocus(position)}
                        onClick={(event) => {
                            event.stopPropagation()
                            handler.handleActivate(element)
                        }}
                    />
                ))}
            </div>
        </>
    )
}
