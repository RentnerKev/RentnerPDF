import {
    type ChangeEvent,
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
} from 'react'
import { playgroundExamples } from '../../../config/examples.ts'
import { fetchAppSource } from '../../../lib/dev/app-files.ts'
import { keepForReload, takeFromReload } from '../../../lib/dev/session.ts'
import { describeProblems } from '../../../lib/document/describe.ts'
import type {
    KeyedProblemView,
    LabeledLocation,
} from '../../../lib/document/Types/problems.ts'
import type {
    EditorDiagnostic,
    EditorReveal,
} from '../../../lib/editor/Types/editor.ts'
import type {
    DocumentRenderState,
    DocumentSelection,
    PanelProblem,
    PlaygroundExample,
    PlaygroundLogicResult,
} from '../Types/playground.ts'
import { useDevServer } from './useDevServer.ts'
import { useDocumentRender } from './useDocumentRender.ts'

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

const messageOf = (error: unknown): string =>
    error instanceof Error ? error.message : String(error)

/** A problem for the panel: its location is a link when it can be shown. */
const panelProblem = (
    view: KeyedProblemView,
    canReveal: (location: LabeledLocation) => boolean,
): PanelProblem => ({
    ...view,
    canReveal: view.location !== undefined && canReveal(view.location),
})

async function fetchExample(
    file: string,
    signal: AbortSignal,
): Promise<string> {
    // Relative to the page, so the build works below any path.
    const response = await fetch(`examples/${file}`, { signal })
    if (!response.ok) {
        throw new Error(
            `Cannot load the example ${file} (HTTP ${response.status}).`,
        )
    }
    return response.text()
}

/** The picker's value of a selection. */
const selectionValue = ({ kind, id }: DocumentSelection): string =>
    `${kind}:${id}`

/** What a previous page kept across a development reload, if valid. */
interface KeptState {
    readonly selection: DocumentSelection
    /** The app file the editor showed, or the example's edited source. */
    readonly file?: string
    readonly source?: string
}

function readKept(value: unknown): KeptState | undefined {
    if (typeof value !== 'object' || value === null) return undefined
    const { selection, file, source } = value as Record<string, unknown>
    if (typeof selection !== 'object' || selection === null) return undefined
    const { kind, id } = selection as Record<string, unknown>
    if ((kind !== 'example' && kind !== 'app') || typeof id !== 'string') {
        return undefined
    }
    return {
        selection: { kind, id },
        ...(typeof file === 'string' ? { file } : {}),
        ...(typeof source === 'string' ? { source } : {}),
    }
}

// Read once per page load: React may run the mount effect twice.
const kept =
    process.env.PLAYGROUND_DEV === 'true'
        ? readKept(takeFromReload())
        : undefined

/** `invoice` for the example `invoice` or the app file `src/invoice.tsx`. */
const documentName = (
    selection: DocumentSelection,
    appFile: string | undefined,
): string =>
    selection.kind === 'example'
        ? selection.id || 'document'
        : (/([^/]+?)(\.[^./]+)?$/.exec(appFile ?? '')?.[1] ?? 'document')

export function usePlaygroundLogic(): PlaygroundLogicResult {
    const [selection, setSelection] = useState<DocumentSelection>({
        kind: 'example',
        id: initialExample?.id ?? '',
    })
    const [exampleSource, setExampleSource] = useState('')
    const [source, setSource] = useState('')
    const [file, setFile] = useState(initialExample?.file ?? 'document.tsx')
    const [reveal, setReveal] = useState<EditorReveal | undefined>(undefined)
    const sourceRequest = useRef<AbortController | undefined>(undefined)
    const editedWhileLoading = useRef(false)
    const revealCount = useRef(0)
    const {
        state: render,
        handler: { handleCancel, handleSchedule },
    } = useDocumentRender()
    const isEdited = exampleSource !== '' && source !== exampleSource
    const readOnly = selection.kind === 'app'

    /** Aborts the previous source load and starts a new one. */
    const nextSourceRequest = useCallback((): AbortSignal => {
        sourceRequest.current?.abort()
        const controller = new AbortController()
        sourceRequest.current = controller
        return controller.signal
    }, [])

    const handleLoadExample = useCallback(
        (example: PlaygroundExample, keptSource?: string) => {
            handleCancel()
            const signal = nextSourceRequest()
            editedWhileLoading.current = false
            setSelection({ kind: 'example', id: example.id })
            setFile(example.file)
            setExampleSource('')
            setReveal(undefined)

            const load = async () => {
                let text: string
                try {
                    text = await fetchExample(example.file, signal)
                } catch (error) {
                    text = `// ${messageOf(error)}\n`
                }
                if (signal.aborted) return
                setExampleSource(text)
                if (editedWhileLoading.current) return
                const next = keptSource ?? text
                setSource(next)
                handleSchedule({
                    kind: 'source',
                    source: next,
                    file: example.file,
                })
            }
            void load()
        },
        [handleCancel, handleSchedule, nextSourceRequest],
    )

    /** Shows `shown`, one of the app file's sources, read-only. */
    const showAppSource = useCallback(
        (id: string, shown: string, line?: number) => {
            const signal = nextSourceRequest()
            const load = async () => {
                let text: string
                try {
                    text = await fetchAppSource(id, shown, signal)
                } catch (error) {
                    text = `// ${messageOf(error)}\n`
                }
                if (signal.aborted) return
                setSource(text)
                setFile(shown)
                if (line !== undefined) {
                    revealCount.current += 1
                    setReveal({ line, key: revealCount.current })
                }
            }
            void load()
        },
        [nextSourceRequest],
    )

    const handleLoadApp = useCallback(
        (id: string, shown: string) => {
            handleCancel()
            setSelection({ kind: 'app', id })
            setExampleSource('')
            setReveal(undefined)
            handleSchedule({ kind: 'app', id })
            showAppSource(id, shown)
        },
        [handleCancel, handleSchedule, showAppSource],
    )

    const {
        state: { appFiles, notice },
        handler: { handleDismissNotice },
    } = useDevServer({
        onAppFileChange: (id) => {
            if (selection.kind !== 'app' || selection.id !== id) return
            handleSchedule({ kind: 'app', id })
            showAppSource(id, file)
        },
        onReload: () =>
            keepForReload({
                selection,
                ...(selection.kind === 'app' ? { file } : {}),
                ...(selection.kind === 'example' && isEdited ? { source } : {}),
            }),
    })

    useEffect(() => {
        const keptExample =
            kept?.selection.kind === 'example'
                ? playgroundExamples.find(
                      (example) => example.id === kept.selection.id,
                  )
                : undefined
        if (kept?.selection.kind === 'app' && kept.file !== undefined) {
            handleLoadApp(kept.selection.id, kept.file)
        } else if (keptExample !== undefined) {
            handleLoadExample(keptExample, kept?.source)
        } else if (initialExample !== undefined) {
            handleLoadExample(initialExample)
        }
        return () => sourceRequest.current?.abort()
    }, [handleLoadApp, handleLoadExample])

    const handleSelectDocument = (event: ChangeEvent<HTMLSelectElement>) => {
        const value = event.target.value
        if (value === selectionValue(selection)) return
        const example = playgroundExamples.find(
            (entry) =>
                selectionValue({ kind: 'example', id: entry.id }) === value,
        )
        if (example !== undefined) {
            handleLoadExample(example)
            return
        }
        const app = appFiles.find(
            (entry) => selectionValue({ kind: 'app', id: entry.id }) === value,
        )
        if (app !== undefined) handleLoadApp(app.id, app.file)
    }

    const handleSourceChange = (next: string) => {
        editedWhileLoading.current = true
        setSource(next)
        if (selection.kind === 'example') {
            handleSchedule(
                { kind: 'source', source: next, file },
                editorDebounceMs,
            )
        }
    }

    const handleReset = () => {
        setSource(exampleSource)
        handleSchedule({ kind: 'source', source: exampleSource, file })
    }

    const canReveal = useCallback(
        (location: LabeledLocation) =>
            location.file === file || selection.kind === 'app',
        [file, selection.kind],
    )

    const handleReveal = (location: LabeledLocation) => {
        if (location.file === file) {
            revealCount.current += 1
            setReveal({
                line: location.line,
                ...(location.column === undefined
                    ? {}
                    : { column: location.column }),
                key: revealCount.current,
            })
        } else if (selection.kind === 'app') {
            showAppSource(selection.id, location.file, location.line)
        }
    }

    const appFile = appFiles.find(
        (entry) => selection.kind === 'app' && entry.id === selection.id,
    )?.file
    const { problems: renderProblems } = render
    const problems = useMemo(
        () =>
            describeProblems(renderProblems).map((view) =>
                panelProblem(view, canReveal),
            ),
        [canReveal, renderProblems],
    )
    const diagnostics = useMemo(
        () =>
            problems.flatMap((view): EditorDiagnostic[] =>
                view.location?.file === file
                    ? [
                          {
                              line: view.location.line,
                              ...(view.location.column === undefined
                                  ? {}
                                  : { column: view.location.column }),
                              severity: view.tone,
                              message: `${view.label}: ${view.message}`,
                          },
                      ]
                    : [],
            ),
        [file, problems],
    )

    return {
        state: {
            examples: playgroundExamples,
            appFiles,
            documentValue: selectionValue(selection),
            source,
            file,
            readOnly,
            isEdited,
            render,
            renderSummary: renderSummary(render),
            problems,
            diagnostics,
            ...(reveal === undefined ? {} : { reveal }),
            ...(notice === undefined ? {} : { notice }),
            downloadName: `${documentName(selection, appFile)}.pdf`,
        },
        handler: {
            handleSelectDocument,
            handleSourceChange,
            handleReset,
            handleReveal,
            handleDismissNotice,
        },
    }
}
