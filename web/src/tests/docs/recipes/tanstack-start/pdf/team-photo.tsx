/** @jsxImportSource react */
// Snippet of docs/recipes/tanstack-start.md: a photo in the server bundle.

// #region photo
import { Image } from '@rentnerkev/pdf/react'
import photo from './photo.jpg?inline'

export function TeamPhoto() {
    return <Image src={photo} alt="Unser Team" className="w-[35mm]" />
}
// #endregion photo
