export interface Position {
    readonly line: number
    readonly character: number
}

export interface CompletionItem {
    readonly label: string
    readonly kind?: number
    readonly detail?: string
}

export type CompletionResult =
    | readonly CompletionItem[]
    | {
          readonly isIncomplete: boolean
          readonly items: readonly CompletionItem[]
      }
    | null

export interface HoverResult {
    readonly contents:
        | string
        | {
              readonly kind?: string
              readonly language?: string
              readonly value: string
          }
        | readonly (string | { readonly value: string })[]
}

export interface Diagnostic {
    readonly message: string
    readonly code?: string | number
    readonly severity?: number
}

export interface PublishDiagnosticsParams {
    readonly uri: string
    readonly diagnostics: readonly Diagnostic[]
}

export interface RpcMessage {
    readonly jsonrpc: '2.0'
    readonly id?: number | string
    readonly method?: string
    readonly params?: unknown
    readonly result?: unknown
    readonly error?: { readonly code: number; readonly message: string }
}

export type RequestHandler = (method: string, params: unknown) => unknown
