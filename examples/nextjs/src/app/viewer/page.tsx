'use client'

import dynamic from 'next/dynamic'

// The viewer needs the browser. `ssr: false` works with a file of the app,
// not with `import('@rentnerkev/pdf/viewer')` itself.
const SampleViewer = dynamic(() => import('@/features/sample-viewer'), {
    ssr: false,
})

export default function ViewerPage() {
    return <SampleViewer />
}
