import type { ReportChapter, ReportData } from '../scenarios/Types/report.ts'

// Deterministic placeholder text for S3: the same seed always yields the same
// report, so every adapter and every run prints identical strings.
const words = [
    'quarterly',
    'revenue',
    'customer',
    'service',
    'network',
    'maintenance',
    'project',
    'schedule',
    'budget',
    'review',
    'support',
    'contract',
    'delivery',
    'security',
    'update',
    'backup',
    'server',
    'workstation',
    'licence',
    'training',
    'quality',
    'process',
    'measure',
    'result',
    'planning',
    'operation',
    'department',
    'request',
    'incident',
    'response',
    'capacity',
    'storage',
    'invoice',
    'payment',
    'forecast',
    'risk',
    'audit',
    'compliance',
    'migration',
    'monitoring',
    'the',
    'and',
    'of',
    'for',
    'with',
    'within',
    'after',
    'before',
    'during',
    'across',
] as const

const topics = [
    'Operations',
    'Infrastructure',
    'Customer Service',
    'Security',
    'Projects',
    'Finance',
    'Quality',
    'Outlook',
] as const

/** mulberry32: a small, fast, seeded pseudo-random number generator. */
const random = (seed: number): (() => number) => {
    let state = seed >>> 0
    return () => {
        state = (state + 0x6d2b79f5) >>> 0
        let value = state
        value = Math.imul(value ^ (value >>> 15), value | 1)
        value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
        return ((value ^ (value >>> 14)) >>> 0) / 4294967296
    }
}

export interface TextReportShape {
    readonly seed: number
    readonly chapters: number
    readonly sectionsPerChapter: number
    readonly paragraphsPerSection: number
    readonly sentencesPerParagraph: number
}

/** The S3 footer: "Page 3 of 100", right-aligned in every library. */
export const reportPageLabel = (page: number, total: number): string =>
    `Page ${page} of ${total}`

export const textReport = (shape: TextReportShape): ReportData => {
    const next = random(shape.seed)
    const pick = <T>(values: readonly T[]): T =>
        values[Math.floor(next() * values.length)] as T
    const sentence = (): string => {
        const length = 9 + Math.floor(next() * 8)
        const text = Array.from({ length }, () => pick(words)).join(' ')
        return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`
    }
    const paragraph = (): string =>
        Array.from({ length: shape.sentencesPerParagraph }, sentence).join(' ')
    const chapters: ReportChapter[] = Array.from(
        { length: shape.chapters },
        (_, chapter) => ({
            title: `${chapter + 1} ${pick(topics)} report, part ${chapter + 1}`,
            intro: paragraph(),
            sections: Array.from(
                { length: shape.sectionsPerChapter },
                (_entry, section) => ({
                    heading: `${chapter + 1}.${section + 1} ${pick(topics)} details`,
                    paragraphs: Array.from(
                        { length: shape.paragraphsPerSection },
                        paragraph,
                    ),
                }),
            ),
        }),
    )
    return { title: 'Annual operations report', chapters }
}

/** Every printed string of a report, in reading order. */
export const reportStrings = (report: ReportData): string[] =>
    report.chapters.flatMap((chapter) => [
        chapter.title,
        chapter.intro,
        ...chapter.sections.flatMap((section) => [
            section.heading,
            ...section.paragraphs,
        ]),
    ])
