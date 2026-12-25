import { type MouseEvent, useCallback, useLayoutEffect, useRef } from 'react'
import type { ViewerAnnotations } from '../Types/viewer-annotations.types.ts'

// The package also typechecks without the DOM library.
interface Focusable {
    focus(): void
}

/** `focused` asks for the focus whenever it is a new object. */
export function useAnnotationItem(focused: object | undefined) {
    const input = useRef<HTMLTextAreaElement>(null)
    useLayoutEffect(() => {
        if (focused) (input.current as unknown as Focusable | null)?.focus()
    }, [focused])
    return { refs: { input } }
}

export function useViewerAnnotationList({ state, handler }: ViewerAnnotations) {
    const commentButton = useRef<HTMLButtonElement>(null)

    const handleRemove = useCallback(
        (id: number) => {
            handler.handleRemove(id)
            // The button that had the focus is gone.
            const button = commentButton.current as unknown as Focusable | null
            button?.focus()
        },
        [handler],
    )

    function handleCommentButton(event: MouseEvent) {
        // Without a pointer, there is no place to click.
        if (state.isPlacing) handler.handleCancel()
        else if (event.detail === 0) handler.handleComment()
        else handler.handlePlacing()
    }

    return {
        handler: { handleRemove, handleCommentButton },
        refs: { commentButton },
    }
}
