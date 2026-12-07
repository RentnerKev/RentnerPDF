// The marker of the components of `@rentnerkev/pdf/react`: the own JSX
// runtime recognizes them by it and names the mix-up. Free of React imports,
// so the JSX runtime can check it without loading React.

/** Marks the React components; the property's value is the component's name. */
export const REACT_COMPONENT = Symbol.for('rentnerpdf.react-component')

/** Names `component` and marks it as a component of `@rentnerkev/pdf/react`. */
export function markReactComponent<Component extends (props: never) => unknown>(
    component: Component,
    name: string,
): Component {
    Object.defineProperty(component, 'name', { value: name })
    Object.defineProperty(component, REACT_COMPONENT, { value: name })
    return component
}
