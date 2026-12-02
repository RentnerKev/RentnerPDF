// Snippets of docs/usage.md: local documentation for tools and AI agents.
// #region ai
import {
    getPackageApi,
    getPackageDocumentation,
    getPackageExamples,
    getPackageInfo,
    searchPackageDocumentation,
} from '@rentnerkev/pdf/ai'

console.log(getPackageInfo().version)
console.log(getPackageDocumentation('usage').content)
console.log(getPackageDocumentation('readme').path)
console.log(getPackageApi({ subpath: './react', symbol: 'renderToPdf' }))
console.log(searchPackageDocumentation('createEngine'))
console.log(getPackageExamples())
// #endregion ai
