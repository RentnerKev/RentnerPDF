/** @jsxImportSource react */
import { useCodeEditorLogic } from './Hooks/useCodeEditorLogic.ts'
import type { EditorProps } from './Types/editor.types.ts'

export function Editor(props: EditorProps) {
    const { refs } = useCodeEditorLogic(props)

    return (
        <div className="flex min-h-0 flex-1 flex-col">
            <p className="flex justify-between gap-4 border-b border-gray-200 px-4 py-1 text-xs text-gray-500 dark:border-gray-800 dark:text-gray-400">
                <span className="truncate font-mono">
                    {props.file}
                    {props.readOnly ? ' (read-only, from disk)' : ''}
                </span>
                <span className="hidden shrink-0 sm:inline">
                    Ctrl+Space completes · Tab indents · Esc then Tab leaves the
                    editor
                </span>
            </p>
            <div
                ref={refs.container}
                data-testid="editor"
                className="min-h-0 flex-1 overflow-hidden"
            />
        </div>
    )
}
