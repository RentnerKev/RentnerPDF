/** An example document the playground can load into the editor. */
export interface PlaygroundExample {
    readonly id: string
    readonly title: string
    /** File name below `/examples/` (`web/playground/examples`). */
    readonly file: string
}
