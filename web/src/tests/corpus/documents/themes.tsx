// Design tokens from the corpus theme (fixtures/themes/corpus.json): the
// app's `@theme` (brand colors with `oklch()` and `color-mix()`, a title size
// with paired line height and weight, a gutter that a JS override narrows),
// RentnerTable's shared `--color-rentner-*` tokens resolved through the
// `.rentner-pdf` scope and `@media print` instead of the app's dark `:root`
// values, and Tailwind's and RentnerPDF's built-in tokens.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const items = [
    ['Konzeption', '1', '1.200,00 €'],
    ['Umsetzung', '3', '3.600,00 €'],
    ['Abnahme und Übergabe', '1', '450,00 €'],
] as const

export function Themes(): PdfElement {
    return (
        <Document title="Themes" lang="de-DE">
            <Page
                size="A5"
                className="bg-(--rentner-surface) p-page text-sm text-rentner-foreground"
            >
                <View className="bg-brand px-gutter py-3">
                    <Text role="h1" className="text-title text-paper">
                        Angebot
                    </Text>
                    <Text className="text-xs text-brand-muted">
                        Design-Tokens aus der App
                    </Text>
                </View>
                <View className="mt-gutter rounded-card border border-rentner-border bg-rentner-surface p-gutter">
                    <Text className="font-semibold text-rentner-accent">
                        Projekt Musterkunde
                    </Text>
                    <Text className="mt-1 text-rentner-muted">
                        Die Farben folgen dem Papier-Scope statt der dunklen
                        Web-Oberfläche.
                    </Text>
                </View>
                <View className="mt-gutter flex flex-col">
                    {items.map(([label, quantity, amount]) => (
                        <View className="flex flex-row gap-gutter border-b border-rentner-border px-2 py-1 odd:bg-brand-muted">
                            <Text className="grow">{label}</Text>
                            <Text className="w-8 text-right">{quantity}</Text>
                            <Text className="w-24 text-right">{amount}</Text>
                        </View>
                    ))}
                </View>
                <View className="mt-gutter bg-highlight/10 px-gutter py-2">
                    <Text className="font-bold text-highlight">
                        Gültig bis 31.12.2026
                    </Text>
                </View>
                <Text className="mt-4 text-xs text-ink">
                    Seitenrand p-page (20mm), Abstände gutter (5mm aus der
                    JS-Überschreibung).
                </Text>
            </Page>
        </Document>
    )
}
