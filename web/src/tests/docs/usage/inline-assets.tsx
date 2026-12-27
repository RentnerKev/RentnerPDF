// Snippet of docs/usage.md: a picture and a font that Vite puts into the code.

// #region inline
import { createEngine, Image } from '@rentnerkev/pdf'
import brandFont from './Brand-Regular.ttf?inline'
import photo from './photo.jpg?inline'

const engine = await createEngine({ fonts: [brandFont] })
const cover = <Image src={photo} alt="Green hills" />
// #endregion inline

export { cover, engine }
