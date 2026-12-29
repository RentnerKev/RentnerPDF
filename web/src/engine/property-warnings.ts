// `UNKNOWN_PROPERTY` warnings, made from what the components and factories
// found (`components/unknown-properties.ts`).
import { propertyNames } from '../components/property-names.ts'
import type {
    ComponentName,
    UnknownElement,
} from '../components/Types/unknown-properties.types.ts'
import { unknownElements } from '../components/unknown-properties.ts'
import type { SourceLocation } from '../jsx/Types/element.types.ts'
import type { Evaluated } from '../jsx/Types/evaluate.types.ts'
import { closestName } from './closest-name.ts'
import { toRenderResult } from './render-result.ts'
import type { BackendRenderResult } from './Types/backend.types.ts'
import type { SourceLocator } from './Types/errors.types.ts'
import type {
    RenderResult,
    RenderWarning,
} from './Types/render-result.types.ts'

function propertyWarning(
    component: ComponentName,
    name: string,
    path: string,
    source: SourceLocation | undefined,
): RenderWarning {
    const isEvent = /^on[A-Z]/.test(name)
    const suggestion = isEvent
        ? undefined
        : closestName(name, propertyNames[component].split(' '))
    return {
        code: 'UNKNOWN_PROPERTY',
        message: isEvent
            ? `<${component}> ignores \`${name}\`, because a PDF has no events`
            : `<${component}> ignores \`${name}\`, which is none of its properties`,
        // The document itself has no path.
        ...(path === '' ? {} : { path }),
        ...(suggestion === undefined ? {} : { suggestion }),
        ...(source === undefined ? {} : { source }),
    }
}

/**
 * The warnings for the elements with unknown properties. A property that
 * repeats, for example in every row of a table, is reported once per
 * component, at its first element.
 */
export function propertyWarnings(
    elements: Iterable<UnknownElement>,
    locate?: SourceLocator,
): RenderWarning[] {
    const warnings = new Map<string, RenderWarning>()
    for (const { component, names, path } of elements) {
        for (const name of names) {
            const key = `${component} ${name}`
            if (warnings.has(key)) continue
            warnings.set(
                key,
                propertyWarning(component, name, path, locate?.(path)),
            )
        }
    }
    return [...warnings.values()]
}

/**
 * Reads the results of an evaluated document, with its unknown properties.
 * The warnings are made now, so that the reader does not keep the document
 * in memory during the render.
 */
export function documentResult({
    document,
    locate,
}: Evaluated): (result: BackendRenderResult) => RenderResult {
    const warnings = propertyWarnings(unknownElements(document), locate)
    return (result) => toRenderResult(result, warnings, locate)
}
