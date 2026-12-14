/** @jsxImportSource react */
import { TooltipProvider, type TooltipClassNames } from '@rentnerkev/tooltips'
import { Editor } from './Components/Editor/Editor.tsx'
import { Preview } from './Components/Preview.tsx'
import { ProblemsPanel } from './Components/ProblemsPanel.tsx'
import { Toolbar } from './Components/Toolbar.tsx'
import { usePlaygroundLogic } from './Hooks/usePlaygroundLogic.ts'
import { useTooltipContainer } from './Hooks/useTooltipContainer.ts'

const tooltipClasses = {
    content:
        'max-w-xs rounded-md border border-gray-700 bg-gray-900 px-2.5 py-1.5 text-xs font-medium text-white shadow-lg [overflow-wrap:anywhere]',
    arrow: 'fill-gray-900 stroke-gray-700',
    disabledTrigger:
        'shrink-0 rounded-md focus-visible:ring-(--toolbar-accent)',
} satisfies TooltipClassNames

export function Playground() {
    const container = useTooltipContainer()

    return (
        <TooltipProvider
            classNames={tooltipClasses}
            side="bottom"
            sideOffset={6}
            collisionPadding={8}
            delayDuration={350}
            portalContainer={container}
        >
            <PlaygroundContent />
        </TooltipProvider>
    )
}

function PlaygroundContent() {
    const { state, handler } = usePlaygroundLogic()
    return (
        <div className="flex h-dvh flex-col">
            <Toolbar
                documentOptions={state.documentOptions}
                documentValue={state.documentValue}
                isEdited={state.isEdited}
                renderSummary={state.renderSummary}
                status={state.render.status}
                pdfUrl={state.formValues ? undefined : state.render.pdfUrl}
                downloadName={state.downloadName}
                onSelectDocument={handler.handleSelectDocument}
                browserPreview={state.browserPreview}
                onSelectPreview={handler.handleSelectPreview}
                onReset={handler.handleReset}
            />
            <main className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-2">
                <section className="flex min-h-[60vh] flex-col border-gray-200 lg:min-h-0 lg:border-r dark:border-gray-800">
                    <Editor
                        source={state.source}
                        file={state.file}
                        readOnly={state.readOnly}
                        diagnostics={state.diagnostics}
                        reveal={state.reveal}
                        onChange={handler.handleSourceChange}
                    />
                    <ProblemsPanel
                        problems={state.problems}
                        notice={state.notice}
                        onReveal={handler.handleReveal}
                        onDismissNotice={handler.handleDismissNotice}
                    />
                </section>
                <Preview
                    status={state.render.status}
                    downloadName={state.downloadName}
                    formValues={state.formValues}
                    onFormChange={handler.handleFormChange}
                    pdf={state.render.pdf}
                    pdfUrl={state.render.pdfUrl}
                    browserPreview={state.browserPreview}
                />
            </main>
        </div>
    )
}
