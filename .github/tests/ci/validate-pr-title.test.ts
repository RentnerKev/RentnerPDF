import { expect, test } from 'bun:test'
import { validPrTitle } from '../../scripts/ci/validate-pr-title.ts'

test('accepts established commit types and rejects controls and empty descriptions', () => {
    for (const title of [
        'fix: Bug behoben',
        'feat(ui)!: Neue API',
        'deps: update react',
        'refactor(tooltip): Logic extrahiert',
    ])
        expect(validPrTitle(title)).toBe(true)
    for (const title of [
        'fix: ',
        'fix: hello\nworld',
        'feat: test\0',
        'codex: task',
        'fix: \ttest',
    ])
        expect(validPrTitle(title)).toBe(false)
})
