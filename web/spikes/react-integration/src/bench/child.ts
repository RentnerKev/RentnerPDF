import { parseArgs } from 'node:util'
import { createElement, type ReactNode, version } from 'react'
import { loadAddon } from '../native/addon.ts'
import type { Component, PdfNode } from '../own/element.ts'
import { jsx } from '../own/jsx-runtime.ts'
import {
    type PathName,
    type PathRun,
    type RunOptions,
    runOwn,
    runReact,
    runWalker,
} from '../paths.ts'
import { invoiceData, ledgerRows } from '../scenarios/data.ts'
import * as OwnDocuments from '../scenarios/own/documents.tsx'
import * as ReactDocuments from '../scenarios/react/documents.tsx'
import { collectGarbage, heapProbe, summarize } from './harness.ts'

/**
 * Measures one (path, scenario) pair in a fresh process and prints JSON:
 * warm timing loop, then one render with heap sampling, then sizes.
 */
export type ScenarioName = 's2' | 's4-elements' | 's4-data'

const { values } = parseArgs({
    options: {
        path: { type: 'string' },
        scenario: { type: 'string' },
        warmup: { type: 'string', default: '10' },
        iterations: { type: 'string', default: '30' },
    },
})
const path = values.path as PathName
const scenario = values.scenario as ScenarioName
const warmup = Number(values.warmup)
const iterations = Number(values.iterations)

function elements(name: ScenarioName): {
    own: () => PdfNode
    react: () => ReactNode
} {
    if (name === 's2') {
        const data = invoiceData()
        return {
            own: () => jsx(OwnDocuments.Invoice as Component, { data }),
            react: () => createElement(ReactDocuments.Invoice, { data }),
        }
    }
    const rows = ledgerRows(10_000)
    if (name === 's4-elements') {
        return {
            own: () => jsx(OwnDocuments.LedgerElements as Component, { rows }),
            react: () => createElement(ReactDocuments.LedgerElements, { rows }),
        }
    }
    return {
        own: () => jsx(OwnDocuments.LedgerData as Component, { rows }),
        react: () => createElement(ReactDocuments.LedgerData, { rows }),
    }
}

const addon = loadAddon()
const factory = elements(scenario)

function run(options: RunOptions = {}): Promise<PathRun> {
    switch (path) {
        case 'own':
            return runOwn(factory.own(), addon, options)
        case 'walker':
            return Promise.resolve(runWalker(factory.react(), addon, options))
        case 'react-web':
            return runReact(factory.react(), addon, 'web', options)
        case 'react-node':
            return runReact(factory.react(), addon, 'node', options)
    }
}

// Measurements must run one after another.
// oxlint-disable-next-line no-await-in-loop
for (let index = 0; index < warmup; index++) await run()

const totals: number[] = []
const js: number[] = []
const encode: number[] = []
const rust: number[] = []
const rustInternal: number[] = []
for (let index = 0; index < iterations; index++) {
    const started = performance.now()
    // oxlint-disable-next-line no-await-in-loop
    const result = await run()
    totals.push(performance.now() - started)
    js.push(result.phases.js)
    encode.push(result.phases.encode)
    rust.push(result.phases.rust)
    rustInternal.push(result.stats.rustMicros / 1000)
}

collectGarbage()
await new Promise((resolve) => setTimeout(resolve, 20))
collectGarbage()
const baseline = process.memoryUsage()
const probe = heapProbe()
probe.sample()
const timer = setInterval(probe.sample, 1)
await run({ probe: probe.sample })
clearInterval(timer)
probe.sample()

const sized = await run({ measureSizes: true })
const runtime =
    typeof Bun === 'undefined'
        ? `node ${process.version}`
        : `bun ${Bun.version}`
console.log(
    JSON.stringify({
        runtime,
        react: version,
        nodeEnv: process.env.NODE_ENV ?? null,
        path,
        scenario,
        warmup,
        iterations,
        total: summarize(totals),
        js: summarize(js),
        encode: summarize(encode),
        rust: summarize(rust),
        rustInternal: summarize(rustInternal),
        heap: {
            baselineUsed: baseline.heapUsed,
            peakUsedAboveBaseline: probe.peakUsed() - baseline.heapUsed,
            heapTotalGrowth: probe.peakTotal() - baseline.heapTotal,
        },
        maxRss: process.resourceUsage().maxRSS * 1024,
        sizes: {
            transferBytes: sized.transferBytes,
            markupBytes: sized.markupBytes,
            sideChannelBytes: sized.sideChannelBytes,
            nodes: sized.stats.nodes,
            dataRows: sized.stats.dataRows,
        },
    }),
)
