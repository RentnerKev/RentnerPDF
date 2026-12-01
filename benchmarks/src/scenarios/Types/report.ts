export interface ReportSection {
    readonly heading: string
    readonly paragraphs: readonly string[]
}

export interface ReportChapter {
    /** Every chapter starts on a new page. */
    readonly title: string
    readonly intro: string
    readonly sections: readonly ReportSection[]
}

/** A long text report: chapters with headed sections of paragraphs. */
export interface ReportData {
    readonly title: string
    readonly chapters: readonly ReportChapter[]
}
