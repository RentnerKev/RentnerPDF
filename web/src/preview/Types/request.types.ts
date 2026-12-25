import type {
    Face,
    PreviewOutline,
    PreviewPage,
    Resource,
} from './draw-list.types.ts'

export interface PageRange {
    readonly first: number
    readonly count: number
}

/** The content a request lists. It stays available until the answer arrives. */
export interface KnownContent {
    readonly outline: PreviewOutline
    readonly pages: ReadonlyMap<string, PreviewPage>
    readonly resources: ReadonlyMap<string, Resource>
    readonly faces: ReadonlyMap<string, Face>
}
