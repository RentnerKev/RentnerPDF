/** @jsxImportSource react */
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { Playground } from './features/playground/index.tsx'

const root = document.getElementById('root')
if (root === null) throw new Error('The playground page has no #root element.')

createRoot(root).render(
    <StrictMode>
        <Playground />
    </StrictMode>,
)
