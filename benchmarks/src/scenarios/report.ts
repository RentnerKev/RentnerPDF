import {
    reportPageLabel,
    reportStrings,
    textReport,
} from '../lib/text-report.ts'
import type { ReportScenario } from './Types/scenario.types.ts'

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
const pages = 100

export const reportScenario: ReportScenario = {
    id: 's3',
    kind: 'report',
    title: '100-page text report (headings, paragraphs)',
    pages,
    report,
    expectedText: [
        chapters[0]?.title ?? '',
        chapters.at(-1)?.title ?? '',
        middle.slice(0, 80),
        chapters.at(-1)?.sections.at(-1)?.paragraphs.at(-1)?.slice(-80) ?? '',
        reportPageLabel(1, pages),
        reportPageLabel(pages, pages),
    ],
    allText: [
        ...reportStrings(report),
        ...Array.from({ length: pages }, (_, index) =>
            reportPageLabel(index + 1, pages),
        ),
    ],
    note: 'Headings have no keep-with-next in any library (pdfmake would re-run its layout for it).',
}
