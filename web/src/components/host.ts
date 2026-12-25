import type { PdfElement } from '../jsx/Types/element.types.ts'
import type { HostName } from './Types/host.types.ts'

const HOST_NAME = Symbol()
type HostTag = readonly [HostName, object]

/** Creates a built-in component; rendering builds its IR node from the props. */
export function host<P>(name: HostName): (props: P) => PdfElement {
    const component = (_props: P): PdfElement => {
        throw new TypeError(
            `<${name}> is a built-in RentnerPDF component; use it in JSX or with jsx() instead of calling it. In React trees (renderToPdf), use the components from @rentnerkev/pdf/react.`,
        )
    }
    Object.defineProperty(component, 'name', { value: name })
    Object.defineProperty(component, HOST_NAME, { value: [name, component] })
    return component
}

/** Returns the built-in component's name, or `undefined` for other types. */
export function hostName(type: unknown): HostName | undefined {
    if (typeof type !== 'function') return undefined
    const tag = (type as { [HOST_NAME]?: HostTag })[HOST_NAME]
    return tag?.[1] === type ? tag[0] : undefined
}
