import {
    type ChangeEvent,
    type KeyboardEvent,
    useEffect,
    useRef,
    useState,
} from 'react'
import { playgroundExamples } from '../../../config/examples.ts'
import { describeProblem } from '../../../lib/document/describe.ts'
import type {
    DocumentRenderState,
    PlaygroundLogicResult,
} from '../Types/playground.ts'
import { useDocumentRender } from './useDocumentRender.ts'

const indent = '    '

const statusLabel = {
    loading: 'Loading…',
    rendering: 'Rendering…',
    done: 'Rendered',
    failed: 'Failed',
} as const

/** A byte count for people: `812 B`, `41.2 KiB`, `1.3 MiB`. */
function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
    return `${(bytes / 1024 / 1024).toFixed(1)} MiB`
}

/** A duration in milliseconds: `84 ms`, `1.25 s`. */
function formatDuration(milliseconds: number): string {
    return milliseconds < 1000
        ? `${Math.round(milliseconds)} ms`
        : `${(milliseconds / 1000).toFixed(2)} s`
}

function renderSummary({ status, stats }: DocumentRenderState): string {
    const label = statusLabel[status]
    if (stats === undefined) return label
    const pages = stats.pageCount === 1 ? 'page' : 'pages'
    return `${label} · ${stats.pageCount} ${pages} · ${formatBytes(stats.bytes)} · ${formatDuration(stats.milliseconds)} · ${stats.backend}`
}

async function fetchExample(file: string): Promise<string> {
    const response = await fetch(`/examples/${file}`)
    if (!response.ok) {
        throw new Error(
            `Cannot load the example ${file} (HTTP ${response.status}).`,
        )
    }
    return response.text()
}

export function usePlaygroundLogic(): PlaygroundLogicResult {
    const [exampleId, setExampleId] = useState(playgroundExamples[0]?.id ?? '')
    const [exampleSource, setExampleSource] = useState('')
    const [source, setSource] = useState('')
    const [debouncedSource, setDebouncedSource] = useState(source)
    // Tab indents; Escape then Tab leaves the editor (keyboard users).
    const escapePressed = useRef(false)
    useEffect(() => {
        const timer = setTimeout(() => setDebouncedSource(source), 400)
        return () => clearTimeout(timer)
    }, [source])
    const render = useDocumentRender(debouncedSource)
    const example = playgroundExamples.find((entry) => entry.id === exampleId)

    useEffect(() => {
        if (example === undefined) return
        let current = true
        const load = async () => {
            let text: string
            try {
                text = await fetchExample(example.file)
            } catch (error) {
                const message =
                    error instanceof Error ? error.message : String(error)
                text = `// ${message}\n`
            }
            if (!current) return
            setExampleSource(text)
            setSource(text)
        }
        void load()
        return () => {
            current = false
        }
    }, [example])

    const handleSelectExample = (event: ChangeEvent<HTMLSelectElement>) => {
        setExampleId(event.target.value)
    }

    const handleSourceChange = (event: ChangeEvent<HTMLTextAreaElement>) => {
        setSource(event.target.value)
    }

    const handleEditorKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if (event.key === 'Escape') {
            escapePressed.current = true
            return
        }
        const leave = escapePressed.current
        escapePressed.current = false
        if (event.key !== 'Tab' || leave || event.shiftKey) return
        if (event.altKey || event.ctrlKey || event.metaKey) return
        event.preventDefault()
        const editor = event.currentTarget
        const { selectionStart, selectionEnd, value } = editor
        const caret = selectionStart + indent.length
        setSource(
            value.slice(0, selectionStart) + indent + value.slice(selectionEnd),
        )
        requestAnimationFrame(() => editor.setSelectionRange(caret, caret))
    }

    const handleReset = () => {
        setSource(exampleSource)
    }

    return {
        state: {
            examples: playgroundExamples,
            exampleId,
            source,
            isEdited: exampleSource !== '' && source !== exampleSource,
            render,
            renderSummary: renderSummary(render),
            problems: render.problems.map(describeProblem),
            downloadName: `${exampleId || 'document'}.pdf`,
        },
        handler: {
            handleSelectExample,
            handleSourceChange,
            handleEditorKeyDown,
            handleReset,
        },
    }
}
