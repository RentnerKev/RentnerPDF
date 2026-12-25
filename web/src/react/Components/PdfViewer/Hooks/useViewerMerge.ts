import { useRef, type ChangeEvent } from 'react'
import type {
    PickedFile,
    ViewerFile,
    ViewerMergeProps,
} from '../Types/viewer.types.ts'
import {
    addFiles,
    fileLabel,
    moveFile,
    removeFile,
} from '../viewer-arrangement.ts'

// The package also typechecks without the DOM library.
interface FileInput {
    readonly files: ArrayLike<PickedFile> | null
    value: string
    click(): void
}

interface Focusable {
    focus(): void
}

/** The PDFs that the export writes into the same file. */
export function useViewerMerge({ pages, arrange, announce }: ViewerMergeProps) {
    const { files } = pages
    const input = useRef<HTMLInputElement>(null)
    const addButton = useRef<HTMLButtonElement>(null)

    function handlePick() {
        return (input.current as unknown as FileInput | null)?.click()
    }
    function handleFiles(event: ChangeEvent<HTMLInputElement>) {
        const picker = event.currentTarget as unknown as FileInput
        const added = Array.from(picker.files ?? [])
        // The same file can be added again.
        picker.value = ''
        if (!added.length) return
        arrange((arranged) => addFiles(arranged, added))
        const { name } = added[0]!
        const count = added.length
        announce((text) =>
            count === 1
                ? text('fileAdded', `${name} added`, name)
                : text('filesAdded', `${count} PDFs added`, count),
        )
    }
    function handleMove(file: ViewerFile, step: -1 | 1) {
        const moved = moveFile(pages, file.id, step)
        if (moved === pages) return
        arrange(() => moved)
        const place = moved.files.findIndex(({ id }) => id === file.id) + 1
        announce((text) => {
            const name = fileLabel(file, text)
            return text(
                'fileMoved',
                `${name} is now number ${place}`,
                name,
                place,
            )
        })
    }
    function handleRemove(file: ViewerFile) {
        arrange((arranged) => removeFile(arranged, file.id))
        announce((text) => {
            const name = fileLabel(file, text)
            return text('fileRemoved', `${name} removed`, name)
        })
        // The button that had the focus is gone.
        const button = addButton.current as unknown as Focusable | null
        button?.focus()
    }

    return {
        state: { files: files.length > 1 ? files : [] },
        handler: { handlePick, handleFiles, handleMove, handleRemove },
        refs: { input, addButton },
    }
}
