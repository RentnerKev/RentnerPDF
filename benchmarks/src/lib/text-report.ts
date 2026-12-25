import type {
    ReportChapter,
    ReportData,
} from '../scenarios/Types/report.types.ts'
import { random } from './random.ts'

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

interface TextReportShape {
    readonly seed: number
    readonly chapters: number
    readonly sectionsPerChapter: number
    readonly paragraphsPerSection: number
    readonly sentencesPerParagraph: number
}

/** The S3 footer: "Page 3 of 100", right-aligned in every library. */
export function reportPageLabel(page: number, total: number): string {
    return `Page ${page} of ${total}`
}

export function textReport(shape: TextReportShape): ReportData {
    const next = random(shape.seed)
    function pick<T>(values: readonly T[]): T {
        return values[Math.floor(next() * values.length)] as T
    }
    function sentence(): string {
        const length = 9 + Math.floor(next() * 8)
        const text = Array.from({ length }, () => pick(words)).join(' ')
        return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`
    }
    function paragraph(): string {
        return Array.from(
            { length: shape.sentencesPerParagraph },
            sentence,
        ).join(' ')
    }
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
export function reportStrings(report: ReportData): string[] {
    return report.chapters.flatMap((chapter) => [
        chapter.title,
        chapter.intro,
        ...chapter.sections.flatMap((section) => [
            section.heading,
            ...section.paragraphs,
        ]),
    ])
}
