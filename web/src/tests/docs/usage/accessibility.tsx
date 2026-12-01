// Snippets of docs/usage.md: tagged PDF and PDF/UA-1.
import { readFile } from 'node:fs/promises'
import { createEngine } from '@rentnerkev/pdf'

const logo = await readFile('logo.png')
const chart = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 60">
    <rect x="10" y="30" width="20" height="30" fill="#0f766e" />
    <rect x="50" y="15" width="20" height="45" fill="#0f766e" />
    <rect x="90" y="5" width="20" height="55" fill="#0f766e" />
</svg>`

// #region tagged
import {
    Cell,
    Document,
    Image,
    Page,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    View,
} from '@rentnerkev/pdf'

const report = (
    <Document title="Annual report" lang="en" standard="pdf-ua-1">
        <Page
            className="p-page"
            footer={
                <Text className="text-xs">
                    Page <PageNumber />
                </Text>
            }
        >
            <Text role="h1">Annual report</Text>
            <Text>Revenue grew in every region.</Text>
            <Svg src={chart} alt="Bar chart: revenue rose each quarter" />
            <Image src={logo} alt="" className="w-16" />
            <View role="list">
                <View role="listitem" className="flex gap-2">
                    <Text role="label">1.</Text>
                    <Text>The north opened two sites.</Text>
                </View>
            </View>
            <Table>
                <Row header>
                    <Cell>Region</Cell>
                    <Cell>Revenue</Cell>
                </Row>
                <Row>
                    <Cell role="th">North</Cell>
                    <Cell>1,200 €</Cell>
                </Row>
            </Table>
            <Text lang="de">Vielen Dank.</Text>
        </Page>
    </Document>
)
// #endregion tagged

const engine = await createEngine()
const result = await engine.renderDetailed(report)

export { result }
