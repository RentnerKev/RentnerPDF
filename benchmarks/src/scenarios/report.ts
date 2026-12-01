import { reportStrings, textReport } from '../lib/text-report.ts'
import type { ReportScenario } from './Types/scenario.ts'

// 25 chapters of about three and a half pages; each starts on a new page, so
// every library ends at 100 pages even if its line breaks differ slightly.
const report = textReport({
    seed: 2026,
    chapters: 25,
    sectionsPerChapter: 4,
    paragraphsPerSection: 4,
    sentencesPerParagraph: 10,
})

const chapters = report.chapters
const middle = chapters[12]?.sections[2]?.paragraphs[1] ?? ''

export const reportScenario: ReportScenario = {
    id: 's3',
    kind: 'report',
    title: '100-page text report (headings, paragraphs)',
    pages: 100,
    report,
    expectedText: [
        chapters[0]?.title ?? '',
        chapters.at(-1)?.title ?? '',
        middle.slice(0, 80),
        chapters.at(-1)?.sections.at(-1)?.paragraphs.at(-1)?.slice(-80) ?? '',
    ],
    allText: reportStrings(report),
    note: 'Defined without page numbers until RentnerPDF gets page-number placeholders (D-10, Phase 2); all libraries render it without them.',
}
