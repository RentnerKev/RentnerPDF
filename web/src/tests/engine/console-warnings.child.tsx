// Renders a document with warnings; `console-warnings.test.ts` reads what
// arrives in the console. The argument says how the document renders.
import { createElement } from 'react'
import {
    createEngine,
    Document,
    type EngineOptions,
    Page,
    Text,
} from '../../index.ts'
import * as React from '../../react.ts'

const unknown: object = { language: 'de' }

function input() {
    return (
        <Document>
            <Page>
                <Text className="pading-4" {...unknown}>
                    Text
                </Text>
            </Page>
        </Document>
    )
}

const mode = process.argv[2]
const options: EngineOptions =
    mode === 'silenced' ? { onWarning: () => undefined } : {}
const engine = await createEngine({ backend: 'native', ...options })

if (mode === 'returned') {
    await engine.renderDetailed(input())
    for await (const result of engine.renderMany([input()])) {
        if (!result.ok) throw result.error
    }
} else {
    await engine.render(input())
    await engine.render(input())
    engine.renderSync(input())
    await engine.renderPreview(input())
    await new Response(engine.renderToStream(input())).bytes()
}
if (mode === 'engines') {
    const second = await createEngine({ backend: 'wasm' })
    await second.render(input())
    await second.close()
}
if (mode === 'react') {
    const element = createElement(
        React.Document,
        null,
        createElement(
            React.Page,
            null,
            createElement(React.Text, { className: 'text-larg' }, 'Text'),
        ),
    )
    await React.renderToPdf(element, { engine })
    await React.renderToPreview(element, { engine })
}
await engine.close()
