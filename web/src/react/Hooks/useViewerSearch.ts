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
const empty: readonly PdfSearchMatch[] = []

export interface ViewerSearch {
    readonly input: RefObject<HTMLInputElement | null>
    readonly isOpen: boolean
    readonly query: string
    readonly matches: readonly PdfSearchMatch[]
    readonly active: PdfSearchMatch | undefined
    readonly status: string
    readonly setQuery: (query: string) => void
    readonly open: () => void
    readonly close: () => void
    readonly next: () => void
    readonly previous: () => void
}

interface Results {
    readonly request: object
    readonly matches: readonly PdfSearchMatch[]
    readonly done: boolean
    readonly failed: boolean
}

export function useViewerSearch(
    pdf: PdfViewerDocument | undefined,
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
    const term = isOpen ? searchTerm(query) : ''
    const request = useMemo(() => ({ pdf, term }), [pdf, term])
    const current = results?.request === request ? results : undefined
    const matches = current?.matches ?? empty
    const index = selection?.request === request ? selection.index : 0
    const active = matches[index]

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
        if (isOpen) focus()
    }, [isOpen, focus])

    useEffect(() => {
        setResults(undefined)
        setSelection(undefined)
        if (!request.term || !request.pdf) return
        const document = request.pdf
        const controller = new AbortController()
        const { signal } = controller
        const search = async () => {
            const found: PdfSearchMatch[] = []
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
                    found.push(...hits)
                    if (hits.length && (first || page % 16 === 0)) {
                        setResults({
                            request,
                            matches: found.slice(),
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
                setResults({ request, matches: found, done: true, failed })
        }
        const debounce = setTimeout(() => {
            void search()
        }, 140)
        return () => {
            clearTimeout(debounce)
            controller.abort()
        }
    }, [request, onError])

    useEffect(() => {
        if (active) goToPage(active.page, active.y, active.x)
    }, [active, goToPage])

    const move = (step: number) => {
        if (matches.length)
            setSelection({
                request,
                index: (index + step + matches.length) % matches.length,
            })
    }
    let status = ''
    if (term) {
        if (matches.length)
            status =
                String(index + 1) +
                ' of ' +
                String(matches.length) +
                (matches.length === maxMatches ? '+' : '')
        else status = current?.done ? 'No matches' : 'Searching…'
        if (current?.failed) status += ' (partial)'
    }
    return {
        input,
        isOpen,
        query,
        matches,
        active,
        status,
        setQuery,
        open,
        close,
        next: () => move(1),
        previous: () => move(-1),
    }
}
