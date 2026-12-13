/** @jsxImportSource @rentnerkev/pdf */
import { Anchor, Document, Link, Page, Text } from '@rentnerkev/pdf'

export function interactionDocument() {
    return (
        <Document title="Viewer interactions" lang="en">
            <Page size="A5" className="p-[16mm] text-lg">
                <Text className="mb-4">CopyToken42</Text>
                <Text className="mb-4">Spotted koala</Text>
                <Link href="#details">
                    <Text className="mb-4">Go to details</Text>
                </Link>
                <Link href="https://viewer-links.example/guide">
                    <Text>External guide</Text>
                </Link>
            </Page>
            <Page size="A5" className="p-[16mm] text-lg">
                <Anchor id="details" />
                <Text className="mb-4">Details page</Text>
                <Text>SPOTTED KOALA</Text>
            </Page>
            <Page size="A5" className="p-[16mm] text-lg">
                <Text>The spotted koala lives here.</Text>
            </Page>
        </Document>
    )
}
