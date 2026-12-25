import type { TypographyScenario } from './Types/scenario.types.ts'

const title = 'Multilingual typography'
const latin =
    'Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und Leistungen des Abrechnungszeitraums.'
const arabic = 'العربية'
const chinese = '中文排版测试'
const emoji = '😀'
const text = [title, latin, arabic, chinese, emoji]

export const typographyScenario: TypographyScenario = {
    id: 's6',
    kind: 'typography',
    title,
    pages: 1,
    latin,
    arabic,
    chinese,
    emoji,
    expectedText: text,
    allText: text,
    note: 'German automatic hyphenation, right-to-left Arabic, Simplified Chinese and color emoji use the pinned fonts in fixtures/fonts. The text gate checks the original content across line breaks.',
}
