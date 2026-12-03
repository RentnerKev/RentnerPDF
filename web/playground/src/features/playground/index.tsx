/** @jsxImportSource react */
import { Editor } from './Components/Editor.tsx'
import { Preview } from './Components/Preview.tsx'
import { ProblemsPanel } from './Components/ProblemsPanel.tsx'
import { Toolbar } from './Components/Toolbar.tsx'
import { usePlaygroundLogic } from './Hooks/usePlaygroundLogic.ts'

export function Playground() {
    const { state, handler } = usePlaygroundLogic()

    return (
        <div className="flex h-dvh flex-col">
            <Toolbar
                examples={state.examples}
                exampleId={state.exampleId}
                isEdited={state.isEdited}
                renderSummary={state.renderSummary}
                pdfUrl={state.render.pdfUrl}
                downloadName={state.downloadName}
                onSelectExample={handler.handleSelectExample}
                onReset={handler.handleReset}
            />
            <main className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-2">
                <section className="flex min-h-[60vh] flex-col border-gray-200 lg:min-h-0 lg:border-r dark:border-gray-800">
                    <Editor
                        source={state.source}
                        onChange={handler.handleSourceChange}
                        onKeyDown={handler.handleEditorKeyDown}
                    />
                    <ProblemsPanel problems={state.problems} />
                </section>
                <Preview
                    status={state.render.status}
                    pdfUrl={state.render.pdfUrl}
                />
            </main>
        </div>
    )
}
