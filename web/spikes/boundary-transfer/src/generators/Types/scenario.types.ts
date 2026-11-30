import type { IrDocument } from '../../ir/Types/ir.types.ts'

export type ScenarioId =
    | 'nodes-1k'
    | 'nodes-100k'
    | 's2-invoice'
    | 's4-table'
    | 's12-ledger'
    | 's8-batch'

export interface Scenario {
    id: ScenarioId
    label: string
    /**
     * Generates the application data (not measured) and returns the tree
     * builder, which stands in for JSX evaluation and is measured.
     */
    prepare(): () => IrDocument[]
}
