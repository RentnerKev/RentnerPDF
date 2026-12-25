import type { DatasetAttributes } from './Types/props.types.ts'

/** `line-id` as `lineId`, like the DOM names the attribute `data-line-id`. */
function camelCase(name: string): string {
    return name.replace(/-([a-z])/g, (_, letter: string) =>
        letter.toUpperCase(),
    )
}

/**
 * The `dataset` and the `data-*` attributes of an element, or `undefined`
 * without any. Attributes win over the `dataset`.
 */
export function datasetOf(
    attributes: DatasetAttributes,
): Record<string, string> | undefined {
    let result: Record<string, string> | undefined =
        attributes.dataset === undefined
            ? undefined
            : Object.fromEntries(
                  Object.entries(attributes.dataset).map(([name, value]) => [
                      name,
                      String(value),
                  ]),
              )
    // Runs for every element, and most have none of these attributes: the
    // hyphen rules out all other names but `aria-label` without a search.
    for (const name in attributes) {
        if (name.charCodeAt(4) !== 45 || !name.startsWith('data-')) continue
        const value: unknown = Reflect.get(attributes, name)
        if (value === undefined || value === null) continue
        result ??= {}
        // eslint-disable-next-line @typescript-eslint/no-base-to-string -- attributes become text like in the DOM
        result[camelCase(name.slice(5))] = String(value)
    }
    return result
}
