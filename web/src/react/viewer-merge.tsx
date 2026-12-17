/** @jsxImportSource react */
import type { ReactElement } from 'react'
import { useViewerMerge } from './Hooks/useViewerMerge.ts'
import type { ViewerMergeProps } from './Types/viewer.ts'
import { fileLabel } from './viewer-arrangement.ts'
import { withTooltip } from './viewer-tooltip.tsx'

/** Adds other PDFs to the export and puts them before or after the document. */
export function ViewerMerge(props: ViewerMergeProps): ReactElement {
    const { part, icons } = props
    const { state, handler, refs } = useViewerMerge(props)
    const { files } = state

    // A button at the end of the list keeps the focus, so it is not disabled.
    const button = (
        action: 'moveFileUpButton' | 'moveFileDownButton' | 'removeFileButton',
        label: string,
        text: string,
        onClick: () => void,
        isOff = false,
    ) =>
        withTooltip(
            part,
            <button
                type="button"
                {...part('button', 'compactButton', action)}
                aria-label={label}
                aria-disabled={isOff || undefined}
                onClick={onClick}
            >
                {icons?.[action] ?? text}
            </button>,
        )
    return (
        <>
            {files.length > 0 && (
                <ol aria-label="PDFs to merge" {...part('mergeList')}>
                    {files.map((file, index) => {
                        const name = fileLabel(file)
                        return (
                            <li key={file.id} {...part('mergeItem')}>
                                <span {...part('mergeName')} title={name}>
                                    {name}
                                </span>
                                {button(
                                    'moveFileUpButton',
                                    `Move ${name} up`,
                                    '↑',
                                    () => handler.handleMove(file, -1),
                                    index === 0,
                                )}
                                {button(
                                    'moveFileDownButton',
                                    `Move ${name} down`,
                                    '↓',
                                    () => handler.handleMove(file, 1),
                                    index === files.length - 1,
                                )}
                                {file.file &&
                                    button(
                                        'removeFileButton',
                                        `Remove ${name}`,
                                        '×',
                                        () => handler.handleRemove(file),
                                    )}
                            </li>
                        )
                    })}
                </ol>
            )}
            <input
                type="file"
                accept="application/pdf,.pdf"
                multiple
                hidden
                aria-label="PDFs to add"
                ref={refs.input}
                onChange={handler.handleFiles}
            />
            <button
                type="button"
                {...part('button', 'addFilesButton')}
                ref={refs.addButton}
                onClick={handler.handlePick}
            >
                Add PDFs
            </button>
        </>
    )
}
