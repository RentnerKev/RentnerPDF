import type { ViewerAnnotationTools } from './Types/viewer.types.ts'
import {
    ViewerComments,
    ViewerMarks,
} from './Components/ViewerAnnotationLayer.tsx'
import { ViewerAnnotationList } from './Components/ViewerAnnotationList.tsx'
import { readMarks } from './viewer-annotations.ts'

/** Everything about highlights and comments that the live preview leaves out. */
export const annotationTools: ViewerAnnotationTools = {
    List: ViewerAnnotationList,
    Marks: ViewerMarks,
    Comments: ViewerComments,
    readMarks,
}
