/**
 * Regenerates fixtures/merge-cases.json from src/merge-cases.ts.
 * Run: bun run fixtures:merge
 */
import {
    buildMergeFixture,
    mergeFixturePath,
    serializeMergeFixture,
} from '../src/merge-fixture.ts'

const fixture = buildMergeFixture()
await Bun.write(mergeFixturePath, serializeMergeFixture(fixture))
const changed = fixture.cases.filter(
    (mergeCase) => mergeCase.merged !== mergeCase.input,
).length
console.log(
    `Wrote ${fixture.cases.length} cases (${changed} changed by twMerge) to ${mergeFixturePath.pathname}`,
)
