/**
 * Typed inline style. Keys and number semantics follow React DOM: numbers
 * mean CSS pixels unless the property is unitless (`lineHeight`, `opacity`,
 * `flexGrow`, …), so a style object renders the same on screen and on paper.
 * The prototype lists a representative subset; custom properties are allowed.
 */
export interface Style {
    readonly color?: string
    readonly backgroundColor?: string
    readonly fontSize?: number | string
    readonly fontWeight?: number | string
    readonly lineHeight?: number | string
    readonly textAlign?: 'left' | 'center' | 'right' | 'justify'
    readonly padding?: number | string
    readonly margin?: number | string
    readonly marginTop?: number | string
    readonly width?: number | string
    readonly height?: number | string
    readonly gap?: number | string
    readonly flexGrow?: number
    readonly flexDirection?: 'row' | 'column'
    readonly opacity?: number
    readonly borderWidth?: number | string
    readonly borderColor?: string
    readonly [customProperty: `--${string}`]: number | string | undefined
}
