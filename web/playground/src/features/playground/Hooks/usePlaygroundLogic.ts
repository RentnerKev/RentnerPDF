import {
    type ChangeEvent,
    type KeyboardEvent,
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
} from 'react'
import { playgroundExamples } from '../../../config/examples.ts'
import { describeProblems } from '../../../lib/document/describe.ts'
import type {
    DocumentRenderState,
    PlaygroundExample,
    PlaygroundLogicResult,
} from '../Types/playground.ts'
import { useDocumentRender } from './useDocumentRender.ts'

const indent = '    '
const editorDebounceMs = 400
const initialExample = playgroundExamples[0]

const statusLabel = {
    idle: 'Ready to render',
    loading: 'Compiling…',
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

async function fetchExample(
    file: string,
    signal: AbortSignal,
): Promise<string> {
    const response = await fetch(`/examples/${file}`, { signal })
    if (!response.ok) {
        throw new Error(
            `Cannot load the example ${file} (HTTP ${response.status}).`,
        )
    }
    return response.text()
}

export function usePlaygroundLogic(): PlaygroundLogicResult {
    const [exampleId, setExampleId] = useState(initialExample?.id ?? '')
    const [exampleSource, setExampleSource] = useState('')
    const [source, setSource] = useState('')
    // Tab indents; Escape then Tab leaves the editor (keyboard users).
    const escapePressed = useRef(false)
    const caretFrame = useRef<number | undefined>(undefined)
    const exampleRequest = useRef<AbortController | undefined>(undefined)
    const editedWhileLoading = useRef(false)
    const {
        state: render,
        handler: { handleCancel, handleSchedule },
    } = useDocumentRender()
    const { problems: renderProblems } = render
    const problems = useMemo(
        () => describeProblems(renderProblems),
        [renderProblems],
    )

    const cancelCaret = useCallback(() => {
        if (caretFrame.current !== undefined) {
            cancelAnimationFrame(caretFrame.current)
            caretFrame.current = undefined
        }
    }, [])

    const handleLoadExample = useCallback(
        (example: PlaygroundExample) => {
            cancelCaret()
            handleCancel()
            exampleRequest.current?.abort()
            const controller = new AbortController()
            const { signal } = controller
            exampleRequest.current = controller
            editedWhileLoading.current = false
            setExampleSource('')

            const load = async () => {
                let text: string
                try {
                    text = await fetchExample(example.file, signal)
                } catch (error) {
                    const message =
                        error instanceof Error ? error.message : String(error)
                    text = `// ${message}\n`
                }
                if (signal.aborted) return
                setExampleSource(text)
                if (editedWhileLoading.current) return
                setSource(text)
                handleSchedule(text)
            }
            void load()
        },
        [cancelCaret, handleCancel, handleSchedule],
    )

    useEffect(() => {
        if (initialExample !== undefined) handleLoadExample(initialExample)
        return () => {
            exampleRequest.current?.abort()
            cancelCaret()
        }
    }, [cancelCaret, handleLoadExample])

    const handleSelectExample = (event: ChangeEvent<HTMLSelectElement>) => {
        const id = event.target.value
        const example = playgroundExamples.find((entry) => entry.id === id)
        if (example === undefined || id === exampleId) return
        setExampleId(id)
        handleLoadExample(example)
    }

    const handleEdit = (nextSource: string) => {
        cancelCaret()
        editedWhileLoading.current = true
        setSource(nextSource)
        handleSchedule(nextSource, editorDebounceMs)
    }

    const handleSourceChange = (event: ChangeEvent<HTMLTextAreaElement>) => {
        handleEdit(event.target.value)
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
        handleEdit(
            value.slice(0, selectionStart) + indent + value.slice(selectionEnd),
        )
        caretFrame.current = requestAnimationFrame(() => {
            caretFrame.current = undefined
            editor.setSelectionRange(caret, caret)
        })
    }

    const handleReset = () => {
        cancelCaret()
        setSource(exampleSource)
        handleSchedule(exampleSource)
    }

    return {
        state: {
            examples: playgroundExamples,
            exampleId,
            source,
            isEdited: exampleSource !== '' && source !== exampleSource,
            render,
            renderSummary: renderSummary(render),
            problems,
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
