/** @jsxImportSource react */
import type { ComponentProps, ReactElement } from 'react'
import { useViewerMerge } from '../Hooks/useViewerMerge.ts'
import type { ViewerMergeProps } from '../Types/viewer.types.ts'
import { fileLabel } from '../viewer-arrangement.ts'
import { ViewerIcon } from './ViewerIcon.tsx'
import { withTooltip } from '../viewer-tooltip.tsx'

/** Adds other PDFs to the export and puts them before or after the document. */
export function ViewerMerge(props: ViewerMergeProps): ReactElement {
    const { part, icons } = props
    const { state, handler, refs } = useViewerMerge(props)
    const { files } = state
    const { text } = part

    // A button at the end of the list keeps the focus, so it is not disabled.
    function button(
        action: 'moveFileUpButton' | 'moveFileDownButton' | 'removeFileButton',
        label: string,
        icon: ComponentProps<typeof ViewerIcon>['name'],
        onClick: () => void,
        isOff = false,
    ) {
        return withTooltip(
            part,
            <button
                type="button"
                {...part('button', 'compactButton', action)}
                aria-label={label}
                aria-disabled={isOff || undefined}
                onClick={onClick}
            >
                {icons?.[action] ?? <ViewerIcon name={icon} />}
            </button>,
        )
    }
    return (
        <>
            {files.length > 0 && (
                <ol
                    aria-label={text('mergeList', 'PDFs to merge')}
                    {...part('mergeList')}
                >
                    {files.map((file, index) => {
                        const name = fileLabel(file, text)
                        return (
                            <li key={file.id} {...part('mergeItem')}>
                                <span {...part('mergeName')} title={name}>
                                    {name}
                                </span>
                                {button(
                                    'moveFileUpButton',
                                    text(
                                        'moveFileUpButton',
                                        `Move ${name} up`,
                                        name,
                                    ),
                                    'arrowUp',
                                    () => handler.handleMove(file, -1),
                                    index === 0,
                                )}
                                {button(
                                    'moveFileDownButton',
                                    text(
                                        'moveFileDownButton',
                                        `Move ${name} down`,
                                        name,
                                    ),
                                    'arrowDown',
                                    () => handler.handleMove(file, 1),
                                    index === files.length - 1,
                                )}
                                {file.file &&
                                    button(
                                        'removeFileButton',
                                        text(
                                            'removeFileButton',
                                            `Remove ${name}`,
                                            name,
                                        ),
                                        'close',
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
                aria-label={text('addFilesInput', 'PDFs to add')}
                ref={refs.input}
                onChange={handler.handleFiles}
            />
            <button
                type="button"
                {...part('button', 'addFilesButton')}
                ref={refs.addButton}
                onClick={handler.handlePick}
            >
                {text('addFilesButton', 'Add PDFs')}
            </button>
        </>
    )
}
