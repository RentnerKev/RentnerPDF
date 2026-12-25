// `src/index.tsx` of the Cloudflare Workers recipe. Type-checked only: the
// font imports are Data modules that only Wrangler provides. The Workers job
// runs the fixture in `tests/e2e/fixtures/cloudflare-workers`, which creates
// its engine the same way.

// #region worker
import {
    createEngine,
    Document,
    Page,
    Text,
    type Engine,
} from '@rentnerkev/pdf'
import bold from '@rentnerkev/pdf/fonts/NotoSans-Bold.ttf'
import regular from '@rentnerkev/pdf/fonts/NotoSans-Regular.ttf'

let engine: Promise<Engine> | undefined

function Invoice({ number }: { number: string }) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-[20mm]">
                <Text className="text-xl font-bold">Invoice {number}</Text>
            </Page>
        </Document>
    )
}

export default {
    async fetch(): Promise<Response> {
        // One engine per isolate, reused for every request.
        engine ??= createEngine({ defaultFont: false, fonts: [regular, bold] })
        const pdf = await (await engine).render(<Invoice number="RE-1001" />)
        return new Response(pdf, {
            headers: { 'content-type': 'application/pdf' },
        })
    },
}
// #endregion worker
