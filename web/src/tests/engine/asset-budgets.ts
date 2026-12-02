import type { DocumentInput, Limits } from '../../index.ts'
import { fixture } from '../fixtures.ts'

// Both files are synthetic fixtures with small, predictable dimensions.
const image = fixture('images/rgb.png')
const letterhead = fixture('pdf/letterhead.pdf')

export const assetBudgetCases = [
    {
        name: 'total image pixels',
        input: { pages: [{ children: [{ t: 'image', src: image }] }] },
        limits: { maxTotalImagePixels: 799 },
        path: 'pages[0].children[0]',
    },
    {
        name: 'letterhead parsing',
        input: { pages: [{ first: { letterhead: { src: letterhead } } }] },
        limits: { maxLetterheadParseBytes: 1 },
        path: 'pages[0].first.letterhead',
    },
] satisfies readonly {
    name: string
    input: DocumentInput
    limits: Limits
    path: string
}[]
