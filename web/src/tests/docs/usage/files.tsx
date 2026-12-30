// Snippet of docs/usage.md: files of the project.
import { createEngine, Document } from '@rentnerkev/pdf'

// #region files
import { file, Image, Page } from '@rentnerkev/pdf'

const letter = (
    <Page className="p-page" letterhead={file('letterhead.pdf')}>
        <Image src={file('logo.png')} alt="Muster GmbH" className="w-32" />
    </Page>
)
// #endregion files

const engine = await createEngine()
const result = await engine.renderDetailed(<Document>{letter}</Document>)

export { result }
