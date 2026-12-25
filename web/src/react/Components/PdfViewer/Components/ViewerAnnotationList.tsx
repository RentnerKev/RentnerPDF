/** @jsxImportSource react */
import {
    memo,
    useCallback,
    useLayoutEffect,
    useRef,
    type ReactElement,
    type ReactNode,
} from 'react'
import type {
    ViewerAnnotationListProps,
    ViewerPageNavigation,
} from '../Types/viewer.types.ts'
import type { ViewerAnnotations } from '../Hooks/useViewerAnnotations.ts'
import type { ViewerAnnotation } from '../viewer-annotations.ts'
import { targetValue } from '../viewer-commands.ts'
import type { ViewerPart } from '../viewer-styles.ts'
import { thumbnailScroll } from './ViewerThumbnail.tsx'
import { ViewerIcon } from './ViewerIcon.tsx'
import { withTooltip } from '../viewer-tooltip.tsx'

// The package also typechecks without the DOM library.
interface Focusable {
    focus(): void
}

/** A click on a button must not end the selection of the text. */
function keepSelection(event: { preventDefault(): void }) {
    event.preventDefault()
}

const AnnotationItem = memo(function AnnotationItem({
    part,
    icon,
    item,
    focused,
    handler,
    onRemove,
    goToPage,
}: {
    readonly part: ViewerPart
    readonly icon: ReactNode
    readonly item: ViewerAnnotation
    /** Asks for the focus whenever it is a new object. */
    readonly focused: object | undefined
    readonly handler: ViewerAnnotations['handler']
    readonly onRemove: (id: number) => void
    readonly goToPage: ViewerPageNavigation
}): ReactElement {
    const input = useRef<HTMLTextAreaElement>(null)
    useLayoutEffect(() => {
        if (focused) (input.current as unknown as Focusable | null)?.focus()
    }, [focused])
    const { id, annotation } = item
    const { text } = part
    const { pageIndex } = annotation
    const page = pageIndex + 1
    const isComment = annotation.type === 'comment'
    const { x, y } = isComment ? annotation : annotation.boxes[0]!
    return (
        <li {...part('annotationItem')}>
            <div {...part('annotationHeader')}>
                <button
                    type="button"
                    {...part('button', 'annotationLink')}
                    onClick={() => goToPage(pageIndex, y, x)}
                >
                    {isComment
                        ? text('commentLink', `Comment, page ${page}`, page)
                        : text(
                              'highlightLink',
                              `Highlight, page ${page}`,
                              page,
                          )}
                </button>
                {withTooltip(
                    part,
                    <button
                        type="button"
                        {...part(
                            'button',
                            'compactButton',
                            'removeAnnotationButton',
                        )}
                        aria-label={
                            isComment
                                ? text(
                                      'removeComment',
                                      `Remove comment on page ${page}`,
                                      page,
                                  )
                                : text(
                                      'removeHighlight',
                                      `Remove highlight on page ${page}`,
                                      page,
                                  )
                        }
                        onClick={() => onRemove(id)}
                    >
                        {icon ?? <ViewerIcon name="close" />}
                    </button>,
                )}
            </div>
            {isComment ? (
                <textarea
                    ref={input}
                    {...part('input', 'commentInput')}
                    aria-label={text(
                        'commentInput',
                        `Comment on page ${page}`,
                        page,
                    )}
                    placeholder={text('commentPlaceholder', 'Write a comment')}
                    rows={3}
                    value={annotation.text}
                    onChange={(event) =>
                        handler.handleText(id, targetValue(event))
                    }
                />
            ) : (
                <q {...part('annotationText')}>{annotation.text}</q>
            )}
        </li>
    )
})

/** Marks text, adds comments, and lists both with their texts. */
export const ViewerAnnotationList = memo(function ViewerAnnotationList({
    part,
    icons,
    annotations,
    goToPage,
}: ViewerAnnotationListProps): ReactElement {
    const { text } = part
    const { state, handler } = annotations
    const { items, isPlacing, focused } = state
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
    return (
        <>
            <div
                role="group"
                aria-label={text('annotationControls', 'Add to the page')}
                {...part('group', 'annotationControls')}
            >
                {withTooltip(
                    part,
                    <button
                        type="button"
                        {...part('button', 'highlightButton')}
                        aria-label={text(
                            'highlightButton',
                            'Highlight the selected text',
                        )}
                        aria-keyshortcuts="H"
                        onMouseDown={keepSelection}
                        onClick={handler.handleHighlight}
                    >
                        {icons?.highlightButton ??
                            text('highlightButtonText', 'Highlight')}
                    </button>,
                )}
                {withTooltip(
                    part,
                    <button
                        type="button"
                        ref={commentButton}
                        {...part('button', 'commentButton')}
                        aria-label={text('commentButton', 'Add a comment')}
                        aria-keyshortcuts="C"
                        aria-pressed={isPlacing}
                        onMouseDown={keepSelection}
                        onClick={(event) => {
                            // Without a pointer, there is no place to click.
                            if (isPlacing) handler.handleCancel()
                            else if (event.detail === 0) handler.handleComment()
                            else handler.handlePlacing()
                        }}
                    >
                        {icons?.commentButton ??
                            text('commentButtonText', 'Comment')}
                    </button>,
                )}
            </div>
            <p role="status" {...part('annotationStatus')}>
                {state.message?.(text) ??
                    (items.length
                        ? text(
                              'annotationCount',
                              `${items.length} in the downloaded PDF`,
                              items.length,
                          )
                        : text(
                              'noAnnotations',
                              'No highlights or comments yet',
                          ))}
            </p>
            <ul
                aria-label={text('annotationList', 'Highlights and comments')}
                {...part('annotationList')}
                style={thumbnailScroll}
            >
                {items.map((item) => (
                    <AnnotationItem
                        key={item.id}
                        part={part}
                        icon={icons?.removeAnnotationButton}
                        item={item}
                        focused={focused?.id === item.id ? focused : undefined}
                        handler={handler}
                        onRemove={handleRemove}
                        goToPage={goToPage}
                    />
                ))}
            </ul>
        </>
    )
})
