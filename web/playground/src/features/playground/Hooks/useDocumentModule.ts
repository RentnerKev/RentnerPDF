import { useEffect, useState } from 'react'
import { compileSource } from '../../../lib/document/compile.ts'
import type { DocumentModuleState } from '../Types/playground.ts'

const idle: DocumentModuleState = { status: 'idle', problems: [] }

/**
 * Transpiles and loads `source` whenever it changes. Results of an older
 * source that finish late are dropped; the last document stays while new
 * input fails, so its PDF stays visible. Empty source clears the document.
 */
export function useDocumentModule(source: string): DocumentModuleState {
    const [module, setModule] = useState(idle)
    if (source === '' && module !== idle) setModule(idle)

    useEffect(() => {
        if (source === '') return
        let current = true
        setModule((previous) => ({ ...previous, status: 'loading' }))
        const load = async () => {
            const { document, problems } = await compileSource(source)
            if (!current) return
            setModule((previous) =>
                document === undefined
                    ? { ...previous, status: 'failed', problems }
                    : { status: 'ready', document, problems },
            )
        }
        void load()
        return () => {
            current = false
        }
    }, [source])

    return module
}
