// Snippets of docs/usage.md: images, SVG, links and bookmarks.
import { createEngine, Document, Page } from '@rentnerkev/pdf'

// #region images
import { readFile } from 'node:fs/promises'
import { Image, Svg, View } from '@rentnerkev/pdf'

const logo = await readFile('logo.png') // PNG, JPEG, GIF or WebP bytes
const seal = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
</svg>`

const header = (
    <View className="flex items-center justify-between">
        <Image src={logo} alt="Muster GmbH" className="w-32" />
        <Svg src={seal} alt="Seal" className="size-10" />
        <Image src={logo} alt="" className="h-20 w-40 object-contain" />
    </View>
)
// #endregion images

// #region links
import { Anchor, Link, Text } from '@rentnerkev/pdf'

const navigation = (
    <>
        <Text role="h1">Contract</Text>
        <Link href="#terms">
            <Text className="text-blue-700 underline">See the terms</Text>
        </Link>
        <Link href="https://example.com">
            <Text>example.com</Text>
        </Link>
        <Link href="mailto:info@example.com">
            <Text>info@example.com</Text>
        </Link>
        <Text role="h2" id="terms" className="break-before-page">
            Terms
        </Text>
        <Anchor id="appendix" bookmark="Appendix" />
        <Text role="h2" bookmark={false}>
            Not in the outline
        </Text>
    </>
)
// #endregion links

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document>
        <Page className="p-page">
            {header}
            {navigation}
        </Page>
    </Document>,
)

export { result }
