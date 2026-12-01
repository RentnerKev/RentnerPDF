/** @jsxImportSource react */
import type { EditorProps } from '../Types/playground.ts'

export function Editor({ source, onChange, onKeyDown }: EditorProps) {
    return (
        <div className="flex min-h-0 flex-1 flex-col">
            <label
                htmlFor="playground-editor"
                className="flex justify-between border-b border-gray-200 px-4 py-1 text-xs text-gray-500 dark:border-gray-800 dark:text-gray-400"
            >
                <span>Document (TSX, `export default`)</span>
                <span>Tab indents · Esc then Tab leaves the editor</span>
            </label>
            <textarea
                id="playground-editor"
                value={source}
                onChange={onChange}
                onKeyDown={onKeyDown}
                spellCheck={false}
                wrap="off"
                autoCapitalize="off"
                autoComplete="off"
                autoCorrect="off"
                className="min-h-0 flex-1 resize-none bg-white p-4 font-mono text-[13px] leading-5 text-gray-900 outline-none dark:bg-gray-950 dark:text-gray-100"
            />
        </div>
    )
}
