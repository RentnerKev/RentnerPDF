import { useEffect, useRef } from 'react'
import type { CodeEditor } from '../../../../../lib/editor/Types/editor.types.ts'
import type {
    CodeEditorLogicResult,
    EditorProps,
} from '../Types/editor.types.ts'

/**
 * Mounts CodeMirror into `refs.container` once and keeps it in step with
 * the props: text, file, read-only state, problems and reveal requests.
 * The user's edits reach `onChange`; the playground's own changes do not.
 * CodeMirror loads in its own chunk, so the page does not wait for it.
 */
export function useCodeEditorLogic({
    source,
    file,
    readOnly,
    diagnostics,
    reveal,
    onChange,
}: EditorProps): CodeEditorLogicResult {
    const container = useRef<HTMLDivElement | null>(null)
    const editor = useRef<CodeEditor | undefined>(undefined)
    // What the editor shows once it has loaded.
    const latest = useRef({ source, file, readOnly, diagnostics, onChange })

    useEffect(() => {
        latest.current = { source, file, readOnly, diagnostics, onChange }
    })

    useEffect(() => {
        const element = container.current
        if (element === null) return
        let created: CodeEditor | undefined
        let unmounted = false
        async function mount(parent: HTMLElement): Promise<void> {
            const { createCodeEditor } =
                await import('../../../../../lib/editor/editor.ts')
            if (unmounted) return
            const initial = latest.current
            created = createCodeEditor(parent, {
                source: initial.source,
                file: initial.file,
                readOnly: initial.readOnly,
                onChange: (text) => latest.current.onChange(text),
            })
            created.setDiagnostics(initial.diagnostics)
            editor.current = created
        }
        mount(element).catch((error: unknown) => {
            console.error('The code editor did not load.', error)
        })
        return () => {
            unmounted = true
            editor.current = undefined
            created?.destroy()
        }
    }, [])

    useEffect(() => editor.current?.setFile(file), [file])
    useEffect(() => editor.current?.setReadOnly(readOnly), [readOnly])
    useEffect(() => editor.current?.setSource(source), [source])
    useEffect(() => editor.current?.setDiagnostics(diagnostics), [diagnostics])
    useEffect(() => {
        if (reveal !== undefined) editor.current?.reveal(reveal)
    }, [reveal])

    return { refs: { container } }
}
