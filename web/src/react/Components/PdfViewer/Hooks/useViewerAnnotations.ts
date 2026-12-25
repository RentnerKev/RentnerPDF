import { type RefObject, useCallback, useMemo, useRef, useState } from 'react'
import type {
    PdfAnnotation,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import { prepareWriter } from '../../../../viewer/internal-document.ts'
import type { InternalViewerDocument } from '../../../../viewer/Types/document.types.ts'
import { useLatest } from '../../../Hooks/useLatest.ts'
import type {
    ViewerAnnotationTools,
    ViewerPageNavigation,
} from '../Types/viewer.types.ts'
import type { ViewerMessage } from '../Types/viewer-language.types.ts'
import { placeComment, sortAnnotations } from '../viewer-annotations.ts'
import type { PdfSearchMatch } from '../Types/viewer-search.types.ts'
import type {
    ViewerAnnotation,
    ViewerAnnotations,
} from '../Types/viewer-annotations.types.ts'

export const emptyAnnotations: readonly ViewerAnnotation[] = Object.freeze([])

interface AnnotationOptions {
    readonly tools: ViewerAnnotationTools | undefined
    readonly pdf: PdfViewerDocument | undefined
    readonly session: object | undefined
    readonly viewer: RefObject<HTMLElement | null>
    readonly rotation: number
    readonly activePage: number
    readonly activeMatch: PdfSearchMatch | undefined
    readonly goToPage: ViewerPageNavigation
    /** Shows the list with the texts of the comments. */
    readonly openList: () => void
    readonly onError: (error: unknown) => void
    readonly onAnnotationsChange:
        ((annotations: readonly PdfAnnotation[]) => void) | undefined
}

export function useViewerAnnotations(
    options: AnnotationOptions,
): ViewerAnnotations {
    const { session } = options
    const initial = useMemo(
        () => ({ session, items: emptyAnnotations }),
        [session],
    )
    const [current, setCurrent] = useState<{
        readonly session: object | undefined
        readonly items: readonly ViewerAnnotation[]
    }>(initial)
    const [isPlacing, setPlacing] = useState(false)
    const [focused, setFocused] = useState<{ readonly id: number }>()
    const [message, setMessage] = useState<ViewerMessage>()
    const [marks, setMarks] = useState(emptyAnnotations)
    if (current.session !== session) {
        setCurrent(initial)
        setPlacing(false)
        setFocused(undefined)
        setMessage(undefined)
        setMarks(emptyAnnotations)
    }
    const items = current.session === session ? current.items : emptyAnnotations
    const latest = useLatest({ ...options, items })
    const nextId = useRef(0)
    const announce = useCallback(
        (next: ViewerMessage) => setMessage(() => next),
        [],
    )

    const change = useCallback(
        (next: readonly ViewerAnnotation[]) => {
            const { session: owner, onAnnotationsChange } = latest.current
            latest.current.items = next
            setCurrent({ session: owner, items: next })
            onAnnotationsChange?.(
                Object.freeze(next.map(({ annotation }) => annotation)),
            )
        },
        [latest],
    )

    const add = useCallback(
        (annotations: readonly PdfAnnotation[]) => {
            const added = annotations.map((annotation) => ({
                id: nextId.current++,
                annotation: Object.freeze(annotation),
            }))
            const pdf: InternalViewerDocument | undefined = latest.current.pdf
            pdf?.[prepareWriter]?.()
            change(sortAnnotations([...latest.current.items, ...added]))
            return added
        },
        [change, latest],
    )

    const addComment = useCallback(
        (pageIndex: number, x: number, y: number) => {
            const { pdf, openList } = latest.current
            if (!pdf) return
            const place = placeComment(x, y, pdf.getPageSize(pageIndex))
            const [added] = add([
                { type: 'comment', pageIndex, ...place, text: '' },
            ])
            setPlacing(false)
            const page = pageIndex + 1
            announce((text) =>
                text('commentAdded', `Added a comment on page ${page}`, page),
            )
            setFocused({ id: added!.id })
            openList()
        },
        [add, announce, latest],
    )

    const readMarks = useCallback(
        async (usesMatch: boolean) => {
            const {
                session: owner,
                pdf,
                tools,
                viewer,
                rotation,
                activeMatch,
            } = latest.current
            if (!pdf || !tools) return []
            const marks = await tools.readMarks({
                pdf,
                viewer: viewer.current,
                rotation,
                match: usesMatch ? activeMatch : undefined,
            })
            // Another document can open in the meantime.
            return latest.current.session === owner ? marks : []
        },
        [latest],
    )

    const highlight = useCallback(async () => {
        try {
            const marks = await readMarks(true)
            if (marks.length) {
                add(marks)
                const pages = marks.map(({ pageIndex }) => pageIndex + 1)
                announce((text) =>
                    text(
                        'highlightAdded',
                        `Highlighted text on page ${pages.join(', ')}`,
                        pages,
                    ),
                )
            } else {
                announce((text) =>
                    text(
                        'selectText',
                        'Select text on a page or search for it first',
                    ),
                )
                latest.current.openList()
            }
        } catch (error) {
            latest.current.onError(error)
        }
    }, [add, announce, latest, readMarks])

    const comment = useCallback(
        async (canPlace: boolean) => {
            try {
                const [mark] = await readMarks(!canPlace)
                if (mark) {
                    const { x, y } = mark.boxes[0]!
                    addComment(mark.pageIndex, x - 22, y - 4)
                } else if (canPlace) {
                    setPlacing(true)
                    announce((text) =>
                        text(
                            'placeComment',
                            'Click the place for the comment on a page',
                        ),
                    )
                } else {
                    const { activePage, items: present } = latest.current
                    // Below the comments that are already at this corner.
                    const count = present.filter(
                        ({ annotation }) =>
                            annotation.type === 'comment' &&
                            annotation.pageIndex === activePage,
                    ).length
                    const top = 12 + 24 * count
                    addComment(activePage, 12, top)
                    latest.current.goToPage(activePage, top, 12)
                }
            } catch (error) {
                latest.current.onError(error)
            }
        },
        [addComment, announce, latest, readMarks],
    )

    const handler = useMemo(() => {
        function update(
            id: number,
            edit: (annotation: PdfAnnotation) => PdfAnnotation,
        ) {
            change(
                latest.current.items.map((item) =>
                    item.id === id
                        ? {
                              id,
                              annotation: Object.freeze(edit(item.annotation)),
                          }
                        : item,
                ),
            )
        }
        function cancel() {
            setPlacing(false)
            setMessage(undefined)
        }
        return {
            handleHighlight: () => void highlight(),
            handleComment: () => void comment(false),
            handlePlacing: () => void comment(true),
            handleCancel: cancel,
            handlePlace: addComment,
            handleShow: (id: number) => {
                setFocused({ id })
                latest.current.openList()
            },
            handleText: (id: number, text: string) =>
                update(id, (annotation) => ({ ...annotation, text })),
            handleMove: (id: number, x: number, y: number) =>
                update(id, (annotation) => ({
                    ...annotation,
                    ...placeComment(
                        x,
                        y,
                        latest.current.pdf!.getPageSize(annotation.pageIndex),
                    ),
                })),
            handleRemove: (id: number) => {
                const { items: present } = latest.current
                const removed = present.find((item) => item.id === id)
                if (!removed) return
                change(present.filter((item) => item !== removed))
                const { type, pageIndex } = removed.annotation
                const page = pageIndex + 1
                announce((text) =>
                    type === 'comment'
                        ? text(
                              'commentRemoved',
                              `Removed the comment on page ${page}`,
                              page,
                          )
                        : text(
                              'highlightRemoved',
                              `Removed the highlight on page ${page}`,
                              page,
                          ),
                )
            },
            handleMarks: setMarks,
        }
    }, [addComment, announce, change, comment, highlight, latest])

    const byPage = useMemo(() => {
        const pages = new Map<number, ViewerAnnotation[]>()
        for (const item of [...items, ...marks]) {
            const { pageIndex } = item.annotation
            const list = pages.get(pageIndex)
            if (list) list.push(item)
            else pages.set(pageIndex, [item])
        }
        return pages
    }, [items, marks])

    return useMemo(
        () => ({
            state: { items, byPage, isPlacing, focused, message },
            handler,
        }),
        [items, byPage, isPlacing, focused, message, handler],
    )
}
