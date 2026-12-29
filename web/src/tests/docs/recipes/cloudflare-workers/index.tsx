// `src/index.tsx` of the Cloudflare Workers recipe. Type-checked only: the
// font imports are Data modules that only Wrangler provides. The Workers job
// runs the fixture in `tests/e2e/fixtures/cloudflare-workers`, which sets up
// its fonts the same way.

// #region worker
import {
    configurePdf,
    Document,
    Page,
    pdfResponse,
    Text,
} from '@rentnerkev/pdf'
import bold from '@rentnerkev/pdf/fonts/NotoSans-Bold.ttf'
import regular from '@rentnerkev/pdf/fonts/NotoSans-Regular.ttf'

// The first render starts one engine per isolate, which all requests share.
configurePdf({ defaultFont: false, fonts: [regular, bold] })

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
    fetch(request: Request): Promise<Response> {
        return pdfResponse(request, <Invoice number="RE-1001" />, {
            filename: 'RE-1001.pdf',
        })
    },
}
// #endregion worker
