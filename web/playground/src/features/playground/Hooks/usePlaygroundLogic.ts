import {
    type ChangeEvent,
    type KeyboardEvent,
    useEffect,
    useRef,
    useState,
} from 'react'
import { playgroundExamples } from '../../../config/examples.ts'
import { describeProblem } from '../../../lib/document/describe.ts'
import type { PlaygroundLogicResult } from '../Types/playground.ts'
import { useDebouncedValue } from './useDebouncedValue.ts'
import { useDocumentRender } from './useDocumentRender.ts'

const indent = '    '

async function fetchExample(file: string): Promise<string> {
    const response = await fetch(`/examples/${file}`)
    if (!response.ok) {
        throw new Error(
            `Cannot load the example ${file} (HTTP ${response.status}).`,
        )
    }
    return response.text()
}

export function usePlaygroundLogic(): PlaygroundLogicResult {
    const [exampleId, setExampleId] = useState(playgroundExamples[0]?.id ?? '')
    const [exampleSource, setExampleSource] = useState('')
    const [source, setSource] = useState('')
    // Tab indents; Escape then Tab leaves the editor (keyboard users).
    const escapePressed = useRef(false)
    const debouncedSource = useDebouncedValue(source, 400)
    const render = useDocumentRender(debouncedSource)
    const example = playgroundExamples.find((entry) => entry.id === exampleId)

    useEffect(() => {
        if (example === undefined) return
        let current = true
        const load = async () => {
            let text: string
            try {
                text = await fetchExample(example.file)
            } catch (error) {
                const message =
                    error instanceof Error ? error.message : String(error)
                text = `// ${message}\n`
            }
            if (!current) return
            setExampleSource(text)
            setSource(text)
        }
        void load()
        return () => {
            current = false
        }
    }, [example])

    const handleSelectExample = (event: ChangeEvent<HTMLSelectElement>) => {
        setExampleId(event.target.value)
    }

    const handleSourceChange = (event: ChangeEvent<HTMLTextAreaElement>) => {
        setSource(event.target.value)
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
        setSource(
            value.slice(0, selectionStart) + indent + value.slice(selectionEnd),
        )
        requestAnimationFrame(() => editor.setSelectionRange(caret, caret))
    }

    const handleReset = () => {
        setSource(exampleSource)
    }

    return {
        state: {
            examples: playgroundExamples,
            exampleId,
            source,
            isEdited: exampleSource !== '' && source !== exampleSource,
            render,
            problems: render.problems.map(describeProblem),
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
