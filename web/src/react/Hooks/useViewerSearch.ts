import {
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    type RefObject,
} from 'react'
import type { PdfViewerDocument } from '../../viewer/core.ts'
import type { ViewerPageNavigation } from '../Types/viewer.ts'
import {
    findMatches,
    searchTerm,
    type PdfSearchMatch,
} from '../viewer-search.ts'

const maxMatches = 10_000
const searchDelay = 140
/** While someone types, a search through every page waits for a pause. */
const refreshDelay = 400
export const emptyMatches: readonly PdfSearchMatch[] = Object.freeze([])
export const emptyMatchesByPage: ReadonlyMap<
    number,
    readonly PdfSearchMatch[]
> = new Map()

export interface ViewerSearch {
    readonly input: RefObject<HTMLInputElement | null>
    readonly isOpen: boolean
    readonly query: string
    readonly matches: readonly PdfSearchMatch[]
    readonly matchesByPage: ReadonlyMap<number, readonly PdfSearchMatch[]>
    readonly active: PdfSearchMatch | undefined
    readonly status: string
    readonly setQuery: (query: string) => void
    readonly open: () => void
    readonly close: () => void
    /** Goes to the field, which can arrive after `open`. */
    readonly focus: () => void
    readonly next: () => void
    readonly previous: () => void
}

interface Results {
    readonly request: object
    readonly matches: readonly PdfSearchMatch[]
    readonly matchesByPage: ReadonlyMap<number, readonly PdfSearchMatch[]>
    readonly done: boolean
    readonly failed: boolean
}

export function useViewerSearch(
    pdf: PdfViewerDocument | undefined,
    session: object | undefined,
    goToPage: ViewerPageNavigation,
    onError: (error: unknown) => void,
): ViewerSearch {
    const [isOpen, setOpen] = useState(false)
    const [query, setQuery] = useState('')
    const [selection, setSelection] = useState<{
        request: object
        index: number
    }>()
    const [results, setResults] = useState<Results>()
    const input = useRef<HTMLInputElement>(null)
    const term = useMemo(
        () => (isOpen ? searchTerm(query) : ''),
        [isOpen, query],
    )
    const request = useMemo(() => ({ session, term }), [session, term])
    const current = results?.request === request ? results : undefined
    const matches = current?.matches ?? emptyMatches
    const matchesByPage = current?.matchesByPage ?? emptyMatchesByPage
    // A revision of the document can have fewer matches than the last one.
    const index = Math.min(
        selection?.request === request ? selection.index : 0,
        Math.max(0, matches.length - 1),
    )
    const active = matches[index]
    const searched = useRef<object>(undefined)
    const reached = useRef<{ request: object; index: number }>(undefined)

    const focus = useCallback(() => {
        const field = input.current as { focus(): void; select(): void } | null
        field?.focus()
        field?.select()
    }, [])
    const open = useCallback(() => {
        setOpen(true)
        focus()
    }, [focus])
    const close = useCallback(() => setOpen(false), [])
    useEffect(() => {
        // The matches of the last revision stay until the new ones are known.
        const isRefresh = searched.current === request
        searched.current = request
        if (!isRefresh) {
            setResults((previous) =>
                previous === undefined ? previous : undefined,
            )
            setSelection((previous) =>
                previous === undefined ? previous : undefined,
            )
        }
        if (!request.term || !pdf) return
        const document = pdf
        const controller = new AbortController()
        const { signal } = controller
        const search = async () => {
            const found: PdfSearchMatch[] = []
            const byPage = new Map<number, readonly PdfSearchMatch[]>()
            let failed = false
            for (
                let page = 0;
                page < document.pageCount && found.length < maxMatches;
                page++
            ) {
                try {
                    // oxlint-disable-next-line no-await-in-loop -- Keep at most one background request ahead of visible pages.
                    const content = await document.getPageContent(page, {
                        signal,
                        priority: 'background',
                    })
                    if (signal.aborted) return
                    const hits = findMatches(
                        content.text,
                        page,
                        request.term,
                        maxMatches - found.length,
                    )
                    const first = found.length === 0
                    if (hits.length) {
                        found.push(...hits)
                        byPage.set(page, hits)
                    }
                    if (
                        !isRefresh &&
                        hits.length &&
                        (first || page % 16 === 0)
                    ) {
                        setResults({
                            request,
                            matches: found.slice(),
                            matchesByPage: new Map(byPage),
                            done: false,
                            failed,
                        })
                    }
                } catch (error) {
                    if (signal.aborted) return
                    if (!failed) onError(error)
                    failed = true
                }
            }
            if (!signal.aborted)
                setResults({
                    request,
                    matches: found,
                    matchesByPage: byPage,
                    done: true,
                    failed,
                })
        }
        const debounce = setTimeout(
            () => {
                void search()
            },
            isRefresh ? refreshDelay : searchDelay,
        )
        return () => {
            clearTimeout(debounce)
            controller.abort()
        }
    }, [request, pdf, onError])

    useEffect(() => {
        if (!active) return
        // New matches of an edited document do not move the page.
        const last = reached.current
        if (last?.request === request && last.index === index) return
        reached.current = { request, index }
        goToPage(active.page, active.y, active.x)
    }, [active, request, index, goToPage])

    let status = ''
    if (term) {
        if (matches.length)
            status =
                `${index + 1} of ${matches.length}` +
                (matches.length === maxMatches ? '+' : '')
        else status = current?.done ? 'No matches' : 'Searching…'
        if (current?.failed) status += ' (partial)'
    }
    return useMemo(() => {
        const move = (step: number) => {
            if (matches.length)
                setSelection({
                    request,
                    index: (index + step + matches.length) % matches.length,
                })
        }
        return {
            input,
            isOpen,
            query,
            matches,
            matchesByPage,
            active,
            status,
            setQuery,
            open,
            close,
            focus,
            next: () => move(1),
            previous: () => move(-1),
        }
    }, [
        isOpen,
        query,
        request,
        index,
        matches,
        matchesByPage,
        active,
        status,
        open,
        close,
        focus,
    ])
}
