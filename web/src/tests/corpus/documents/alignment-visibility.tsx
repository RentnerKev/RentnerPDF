// Where grid items are in their columns and rows (`justify-items-*`,
// `justify-self-*`, `place-*`), safe alignment of content that is too large,
// and `invisible` boxes, which keep their space: parts of a letter, words,
// links and headings, lists, a figure, table cells and rows, and children
// that are visible again.
import {
    Cell,
    Document,
    Image,
    Link,
    Page,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

function Heading({ children }: { children: string }): PdfElement {
    return (
        <Text role="h2" className="mt-4 mb-1.5 font-bold keep-with-next">
            {children}
        </Text>
    )
}

function Tag({
    children,
    className = '',
}: {
    children: string
    className?: string
}) {
    return (
        <Text className={`bg-sky-200 px-1 text-center ${className}`}>
            {children}
        </Text>
    )
}

function Items({ classes, dir }: { classes: string; dir?: 'rtl' }): PdfElement {
    return (
        <View
            dir={dir}
            className={`grid h-14 grid-cols-2 grid-rows-2 gap-1 border border-gray-300 ${classes}`}
        >
            <Tag>one</Tag>
            <Tag className="bg-sky-300">second</Tag>
            <Tag className="bg-sky-400">3</Tag>
            <Tag className="bg-sky-300">four</Tag>
        </View>
    )
}

const containers = [
    'justify-items-start',
    'justify-items-center',
    'justify-items-end',
    'justify-items-stretch',
    'place-items-center',
    'place-items-end',
    'place-items-baseline',
    'place-items-stretch',
    'grid-cols-[auto_auto] place-content-center',
    'grid-cols-[auto_auto] place-content-between',
    'grid-cols-[auto_auto] place-content-evenly',
    'grid-cols-[auto_auto] place-content-end',
] as const

function Containers(): PdfElement {
    return (
        <View className="grid grid-cols-4 gap-2">
            {containers.map((classes) => (
                <Items key={classes} classes={classes} />
            ))}
            <Items dir="rtl" classes="justify-items-start" />
            <Items dir="rtl" classes="justify-items-end items-end" />
        </View>
    )
}

function Selves(): PdfElement {
    const pattern = corpusImage('images/rgb.png')
    return (
        <View className="grid grid-cols-4 gap-1 border border-gray-300">
            <Tag className="justify-self-start">start</Tag>
            <Tag className="justify-self-center">center</Tag>
            <Tag className="justify-self-end">end</Tag>
            <Tag className="justify-self-stretch">stretch</Tag>
            <View className="col-span-4 grid h-10 grid-cols-4 justify-items-center gap-1 bg-gray-100">
                <Tag className="place-self-start">start</Tag>
                <Tag className="place-self-center">center</Tag>
                <Tag className="place-self-end">end</Tag>
                <Tag className="place-self-stretch">stretch</Tag>
            </View>
            <Image src={pattern} alt="On the left" className="w-10" />
            <Image
                src={pattern}
                alt="In the middle"
                className="w-10 justify-self-center"
            />
            <Image
                src={pattern}
                alt="On the right"
                className="w-10 justify-self-end"
            />
            <Image
                src={pattern}
                alt="As wide as the column"
                className="justify-self-stretch"
            />
        </View>
    )
}

function TooWide({ classes }: { classes: string }): PdfElement {
    return (
        <View className="w-20 border border-gray-300">
            <View className={`flex ${classes}`}>
                <Tag className="w-24 shrink-0">too wide</Tag>
            </View>
        </View>
    )
}

function Safe(): PdfElement {
    return (
        <View className="flex justify-around py-2">
            <TooWide classes="justify-center" />
            <TooWide classes="justify-center-safe" />
            <TooWide classes="justify-end" />
            <TooWide classes="justify-end-safe" />
        </View>
    )
}

function Lines(): PdfElement {
    return (
        <View className="space-y-1">
            <Text>
                {'The answer is '}
                <Text className="invisible">forty-two</Text>
                {', which leaves a gap, and '}
                <Text className="invisible bg-amber-300 underline">
                    {'only '}
                    <Text className="visible">this word</Text>
                    {' is left'}
                </Text>
                {' of a sentence.'}
            </Text>
            <Text className="invisible">
                {'Nothing but '}
                <Link href="https://example.com/shown" className="visible">
                    this link
                </Link>
                {' can be read here.'}
            </Text>
            <Text>
                {'Read '}
                <Link
                    href="https://example.com/draft"
                    className="invisible underline"
                >
                    the draft
                </Link>
                {' or '}
                <Link href="https://example.com/final" className="underline">
                    {'the '}
                    <Text className="invisible">almost</Text>
                    {' final version'}
                </Link>
                {'.'}
            </Text>
        </View>
    )
}

function Boxes(): PdfElement {
    const pattern = corpusImage('images/rgb.png')
    return (
        <View className="flex gap-2">
            <View className="flex-1 rounded-md border border-gray-500 bg-sky-100 p-2 ring-2">
                <Text>Visible</Text>
            </View>
            <View className="invisible flex-1 rounded-md border border-gray-500 bg-sky-100 p-2 shadow-md outline-2">
                <Text role="h3">Invisible</Text>
                <Image src={pattern} alt="Not to be seen" className="w-10" />
            </View>
            <View className="invisible flex-1 border border-gray-500 bg-sky-100 p-2">
                <View className="visible bg-amber-300 p-1">
                    <Text>Visible in an invisible box</Text>
                </View>
                <Text>Not this one</Text>
            </View>
        </View>
    )
}

function Answers({ shown }: { shown: boolean }): PdfElement {
    const answer = shown ? 'visible' : 'invisible'
    return (
        <Table
            columns={[{ width: '1fr' }, { width: '1fr' }, { width: '25mm' }]}
            className="border border-gray-400"
            cellClassName="border border-gray-400 px-2 py-0.5"
        >
            <Row header className="bg-gray-200">
                <Cell>Question</Cell>
                <Cell>Answer</Cell>
                <Cell>Points</Cell>
            </Row>
            <Row>
                <Cell>Capital of France</Cell>
                <Cell className={answer}>Paris</Cell>
                <Cell>2</Cell>
            </Row>
            <Row>
                <Cell>Seven times eight</Cell>
                <Cell>
                    <Text className={answer}>56</Text>
                </Cell>
                <Cell>1</Cell>
            </Row>
            <Row className={answer}>
                <Cell>A bonus question</Cell>
                <Cell>And its answer</Cell>
                <Cell>3</Cell>
            </Row>
        </Table>
    )
}

function Lists(): PdfElement {
    return (
        <View role="list" className="grid grid-cols-3">
            {['First', 'Second', 'Third'].map((name) => (
                <View
                    key={name}
                    role="listitem"
                    className={`flex gap-1 ${name === 'Second' ? 'invisible' : ''}`}
                >
                    <Text role="label">•</Text>
                    <Text>{name}</Text>
                </View>
            ))}
        </View>
    )
}

export function AlignmentVisibility(): PdfElement {
    return (
        <Document title="Alignment and invisible boxes" lang="en" tagged>
            <Page
                size={{ width: 420, height: 480 }}
                className="p-[10mm] text-[7pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Alignment
                </Text>
                <Heading>Items of a grid</Heading>
                <Containers />
                <Heading>One by one</Heading>
                <Selves />
                <Heading>Safe alignment</Heading>
                <Safe />
            </Page>
            <Page
                size={{ width: 420, height: 480 }}
                className="p-[10mm] text-[8pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Invisible boxes
                </Text>
                <Heading>Words and links</Heading>
                <Lines />
                <Text role="h2" className="invisible">
                    An invisible heading
                </Text>
                <Heading>Boxes</Heading>
                <Boxes />
                <Heading>Items of a list</Heading>
                <Lists />
                <Heading>For the pupils</Heading>
                <Answers shown={false} />
                <Heading>For the teacher</Heading>
                <Answers shown />
            </Page>
        </Document>
    )
}
