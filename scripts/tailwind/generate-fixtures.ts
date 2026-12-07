// Regenerates the Tailwind fixtures after a Tailwind, tailwind-merge or
// tailwind.css change (`bun run fixtures:tailwind`):
//
// - fixtures/classname/tailwind-classes.txt and tailwind-variants.txt:
//   every class IntelliSense suggests and every variant, which the Rust
//   coverage test classifies and the support matrix
//   (docs/tailwind-support.md) summarizes;
// - fixtures/classname/tailwind-merge.json: tailwind-merge's output for the
//   cases in merge-cases.ts, which the Rust merge test checks.
//
// web/src/tests/tailwind fails when the committed files drift from the
// installed packages. Then run this script and `bun run support-matrix:update`.
import { writeFile } from 'node:fs/promises'
import {
    classListPath,
    loadDesignSystem,
    serializeList,
    tailwindClassList,
    tailwindVariantList,
    variantListPath,
} from './design-system.ts'
import {
    buildMergeFixture,
    mergeFixturePath,
    serializeMergeFixture,
} from './merge-fixture.ts'

const designSystem = await loadDesignSystem()
const classes = await tailwindClassList(designSystem)
await writeFile(
    classListPath,
    serializeList('every class IntelliSense suggests', classes),
)
const variants = await tailwindVariantList(designSystem)
await writeFile(variantListPath, serializeList('every variant', variants))
const merge = buildMergeFixture()
await writeFile(mergeFixturePath, serializeMergeFixture(merge))
const changed = merge.cases.filter(({ merged, input }) => merged !== input)
console.log(
    `Wrote ${classes.length} classes, ${variants.length} variants and ${merge.cases.length} merge cases (${changed.length} changed by twMerge)`,
)
