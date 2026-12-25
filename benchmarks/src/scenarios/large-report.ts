import {
    reportPageLabel,
    reportStrings,
    textReport,
} from '../lib/text-report.ts'
import type { ReportData } from './Types/report.types.ts'
import type { ReportScenario } from './Types/scenario.types.ts'

// S11: the S3 report at 50 times its length. 1,250 chapters of about three
// and a half pages, each starting on a new page, end at 5,000 pages in every
// library. The text (about 15 MB) is generated on first use, so processes
// that measure other scenarios never pay for it.
const pages = 5_000
let cached: ReportData | undefined
function data(): ReportData {
    return (cached ??= textReport({
        seed: 2026,
        chapters: 1_250,
        sectionsPerChapter: 4,
        paragraphsPerSection: 4,
        sentencesPerParagraph: 10,
    }))
}

export const largeReportScenario: ReportScenario = {
    id: 's11',
    kind: 'report',
    title: 'Very large document: 5,000-page text report (S3 at 50 times the length)',
    pages,
    get report() {
        return data()
    },
    get expectedText() {
        const { chapters } = data()
        return [
            chapters[0]?.title ?? '',
            chapters[625]?.title ?? '',
            chapters.at(-1)?.title ?? '',
            chapters.at(-1)?.sections.at(-1)?.paragraphs.at(-1)?.slice(-80) ??
                '',
            reportPageLabel(1, pages),
            reportPageLabel(pages, pages),
        ]
    },
    get allText() {
        return reportStrings(data())
    },
    textInOrder: true,
    note: 'Stability: a library that crashes or runs out of memory is reported as an error with its message. Page labels other than the first and last are not part of the text check.',
    // One warm sample: a 5,000-page render takes tens of seconds in the
    // engines that finish (the WebAssembly engine on Node.js: about 25 to
    // 40 seconds on CI) and far longer in React-PDF; the first render is
    // measured too.
    sampling: { minSamples: 1, batch: 0, coldRuns: 0 },
    // 30 minutes per library and runtime, so the weekly report ends: on a
    // hosted runner React-PDF did not finish one render in 120 minutes
    // (02.12.2026). The WebAssembly engine on Node.js takes about 25 to 40
    // seconds per render on CI, well within the limit.
    timeLimitMs: 30 * 60_000,
}
