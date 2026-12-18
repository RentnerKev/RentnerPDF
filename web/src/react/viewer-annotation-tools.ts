import type { ViewerAnnotationTools } from './Types/viewer.ts'
import { ViewerComments, ViewerMarks } from './viewer-annotation-layer.tsx'
import { ViewerAnnotationList } from './viewer-annotation-list.tsx'
import { readMarks } from './viewer-annotations.ts'

/** Everything about highlights and comments that the live preview leaves out. */
export const annotationTools: ViewerAnnotationTools = {
    List: ViewerAnnotationList,
    Marks: ViewerMarks,
    Comments: ViewerComments,
    readMarks,
}
