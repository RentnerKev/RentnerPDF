export default function Home() {
    return (
        <main>
            <h1>Invoices</h1>
            <ul>
                <li>
                    <a href="/invoice.pdf">Invoice (App Router)</a>
                </li>
                <li>
                    <a href="/api/report">Report (Pages Router)</a>
                </li>
            </ul>
        </main>
    )
}
