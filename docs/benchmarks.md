# RentnerPDF v1.4.0 vs v1.3.3 benchmarks

Each measurement reads **v1.3.3 → v1.4.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.3 (`63a944a`)](https://github.com/RentnerKev/RentnerPDF/commit/63a944a378c7b1faecd146065ba58e14b21d5b91) · [v1.4.0 (`1d34233`)](https://github.com/RentnerKev/RentnerPDF/commit/1d342339df300ebe20f868a11581e253202cfda4) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/52324899049) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.3 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.26 ms → 0.27 ms | 0.46 ms → 0.47 ms | 7385.1 → 7451.2  | 189.0 ms → 195.1 ms | 124.5 MiB → 125.8 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.33 ms → 0.32 ms | 0.44 ms → 0.40 ms | 5925.1 → 5846.0  | 258.5 ms → 257.9 ms | 149.5 MiB → 146.4 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.15 ms → 0.15 ms | 0.18 ms → 0.18 ms | 9944.7 → 10088.1 | 46.7 ms → 49.6 ms   | 72.5 MiB → 74.0 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.16 ms → 0.17 ms | 0.22 ms → 0.22 ms | 8879.0 → 8938.7  | 95.4 ms → 99.1 ms   | 114.1 MiB → 112.9 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.05 ms → 1.05 ms | 1.27 ms → 1.23 ms | 1108.9 → 1184.2 | 192.1 ms → 196.9 ms | 141.8 MiB → 141.8 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.36 ms → 1.32 ms | 1.80 ms → 1.77 ms | 917.0 → 941.7   | 289.7 ms → 305.7 ms | 172.8 MiB → 165.4 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.76 ms → 0.75 ms | 0.84 ms → 0.84 ms | 1511.7 → 1351.7 | 51.6 ms → 53.2 ms   | 92.8 MiB → 96.4 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.95 ms → 0.94 ms | 1.38 ms → 1.33 ms | 1131.0 → 1198.1 | 111.5 ms → 119.3 ms | 138.3 MiB → 141.1 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 29.9 ms → 30.4 ms | 31.3 ms → 31.2 ms | 33.5 → 33.7 | 229.5 ms → 230.2 ms | 179.2 MiB → 179.2 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 60.5 ms → 62.2 ms | 64.1 ms → 63.9 ms | 16.7 → 16.2 | 393.6 ms → 413.8 ms | 218.8 MiB → 224.4 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 28.8 ms → 29.3 ms | 30.6 ms → 30.4 ms | 34.5 → 34.1 | 87.6 ms → 90.0 ms   | 121.5 MiB → 120.7 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 62.8 ms → 63.7 ms | 66.3 ms → 68.9 ms | 15.9 → 15.5 | 236.9 ms → 240.2 ms | 178.1 MiB → 179.1 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 97.0 ms → 97.3 ms   | 100.0 ms → 99.5 ms  | 10.5 → 10.4 | 427.0 ms → 405.0 ms | 199.1 MiB → 198.7 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 161.0 ms → 156.1 ms | 167.8 ms → 162.8 ms | 6.15 → 6.38 | 662.6 ms → 674.2 ms | 200.1 MiB → 204.3 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 91.7 ms → 92.6 ms   | 93.6 ms → 94.1 ms   | 10.8 → 10.8 | 205.5 ms → 208.4 ms | 146.6 MiB → 147.4 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 146.8 ms → 142.6 ms | 161.2 ms → 145.7 ms | 6.82 → 6.99 | 493.2 ms → 505.4 ms | 164.8 MiB → 165.3 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.74 ms → 1.61 ms | 2.18 ms → 1.99 ms | 677.6 → 670.7 | 221.6 ms → 210.4 ms | 191.7 MiB → 195.3 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.50 ms → 2.50 ms | 3.42 ms → 3.49 ms | 495.9 → 483.2 | 327.1 ms → 335.1 ms | 236.0 MiB → 222.6 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.57 ms → 1.57 ms | 1.94 ms → 1.79 ms | 849.1 → 801.9 | 66.7 ms → 65.6 ms   | 108.2 MiB → 115.1 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.37 ms → 2.28 ms | 3.33 ms → 3.33 ms | 509.4 → 539.5 | 151.3 ms → 157.9 ms | 160.4 MiB → 166.4 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.16 ms → 1.15 ms | 1.22 ms → 1.23 ms | 1960.7 → 1648.2 | 228.1 ms → 230.5 ms | 124.0 MiB → 126.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.21 ms → 1.19 ms | 1.57 ms → 1.59 ms | 1159.8 → 1117.6 | 329.9 ms → 334.9 ms | 156.7 MiB → 156.1 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.67 ms → 0.68 ms | 0.76 ms → 0.76 ms | 1916.3 → 1871.9 | 59.8 ms → 62.4 ms   | 78.4 MiB → 78.9 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.90 ms → 0.89 ms | 1.23 ms → 1.24 ms | 1346.0 → 1391.2 | 126.6 ms → 132.9 ms | 117.4 MiB → 121.7 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 1.05 ms → 1.05 ms | 1.17 ms → 1.26 ms | 1660.4 → 1740.8 | 227.7 ms → 236.8 ms | 135.4 MiB → 137.0 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.22 ms → 1.26 ms | 1.60 ms → 1.70 ms | 1181.2 → 1137.1 | 342.7 ms → 354.5 ms | 155.9 MiB → 173.1 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.63 ms → 0.64 ms | 0.78 ms → 0.82 ms | 2088.2 → 2041.5 | 61.5 ms → 61.4 ms   | 87.7 MiB → 92.2 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.79 ms → 0.82 ms | 1.19 ms → 1.25 ms | 1642.9 → 1576.1 | 137.1 ms → 142.7 ms | 129.8 MiB → 132.3 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 766.0 → 823.1   | 1.50 ms → 1.42 ms | 114.8 MiB → 116.6 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1316.9 → 1295.7 | 1.57 ms → 1.59 ms | 117.3 MiB → 118.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1760.2 → 1771.1 | 1.77 ms → 1.76 ms | 120.1 MiB → 120.9 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2002.2 → 1996.0 | 1.83 ms → 1.82 ms | 120.8 MiB → 124.7 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2049.0 → 2147.6 | 1.88 ms → 1.82 ms | 142.1 MiB → 120.7 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1885.5 → 1894.6 | 1.66 ms → 1.64 ms | 137.0 MiB → 137.9 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 542.4 → 549.6   | 2.75 ms → 2.75 ms | 182.4 MiB → 186.8 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 904.2 → 943.5   | 2.98 ms → 2.99 ms | 227.1 MiB → 239.0 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1092.8 → 1088.5 | 3.62 ms → 3.66 ms | 326.1 MiB → 350.6 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1077.3 → 1066.0 | 3.68 ms → 3.73 ms | 500.2 MiB → 505.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1053.7 → 895.2  | 3.78 ms → 4.42 ms | 799.1 MiB → 942.8 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1544.3 → 1562.0 | 2.58 ms → 2.55 ms | 359.6 MiB → 358.1 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 782.4 → 810.0   | 1.57 ms → 1.52 ms | 88.4 MiB → 88.7 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1354.8 → 1327.2 | 1.62 ms → 1.63 ms | 88.1 MiB → 89.6 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1762.0 → 1761.6 | 1.87 ms → 1.84 ms | 93.1 MiB → 94.3 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1981.3 → 2019.0 | 1.90 ms → 1.85 ms | 96.0 MiB → 96.7 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2051.4 → 2034.6 | 1.88 ms → 1.88 ms | 98.5 MiB → 100.3 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1974.3 → 1980.6 | 1.62 ms → 1.61 ms | 107.8 MiB → 107.4 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 570.8 → 577.5   | 2.82 ms → 2.90 ms | 145.1 MiB → 155.7 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 766.2 → 774.3   | 4.38 ms → 4.47 ms | 206.0 MiB → 213.3 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 719.7 → 751.9   | 5.45 ms → 5.23 ms | 303.1 MiB → 316.4 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 651.9 → 646.1   | 6.03 ms → 6.10 ms | 490.9 MiB → 493.3 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 452.4 → 424.3   | 8.71 ms → 9.28 ms | 758.2 MiB → 791.5 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1332.1 → 1334.6 | 2.98 ms → 2.98 ms | 344.6 MiB → 350.7 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 1885.5 → 1894.6       | +0.3%  | +0.1% to +1.0% |
| Node.js | CPU per invoice  | 1.66 ms → 1.64 ms     | -1.0%  | -1.5% to -0.6% |
| Node.js | CPU cores in use | 3.13 → 3.12           | -0.6%  | -0.9% to -0.1% |
| Node.js | Peak RSS         | 137.0 MiB → 137.9 MiB | +0.5%  | -3.3% to +2.8% |
| Bun     | Docs/s           | 1974.3 → 1980.6       | +0.5%  | -0.4% to +1.6% |
| Bun     | CPU per invoice  | 1.62 ms → 1.61 ms     | -1.0%  | -1.2% to -0.4% |
| Bun     | CPU cores in use | 3.21 → 3.19           | -0.4%  | -1.0% to +0.5% |
| Bun     | Peak RSS         | 107.8 MiB → 107.4 MiB | -0.2%  | -3.0% to +3.6% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s         | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice               | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | -------------- | --------------- | ----------------- | ----------------------------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 438.2 → 439.8  | 0.57× → 0.53×   | 2.63 ms → 2.63 ms | +1.12 ms (+75 %) → +1.22 ms (+86 %) | 218.7 MiB → 220.4 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 978.0 → 983.1  | 0.56× → 0.56×   | 3.05 ms → 3.03 ms | +1.28 ms (+72 %) → +1.27 ms (+72 %) | 220.3 MiB → 228.4 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 355.1 → 353.7  | 0.65× → 0.64×   | 3.88 ms → 3.97 ms | +1.14 ms (+41 %) → +1.22 ms (+44 %) | 295.8 MiB → 302.8 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 757.8 → 740.8  | 0.69× → 0.68×   | 5.24 ms → 5.35 ms | +1.62 ms (+45 %) → +1.69 ms (+46 %) | 442.1 MiB → 449.4 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 466.2 → 465.3  | 0.60× → 0.57×   | 2.53 ms → 2.55 ms | +0.96 ms (+61 %) → +1.03 ms (+68 %) | 102.0 MiB → 98.9 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 1021.1 → 995.1 | 0.58× → 0.56×   | 3.01 ms → 3.04 ms | +1.15 ms (+61 %) → +1.21 ms (+66 %) | 112.6 MiB → 115.7 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 379.2 → 372.4  | 0.66× → 0.64×   | 3.92 ms → 4.04 ms | +1.09 ms (+39 %) → +1.13 ms (+39 %) | 158.9 MiB → 158.9 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 513.8 → 518.0  | 0.71× → 0.69×   | 7.71 ms → 7.63 ms | +2.26 ms (+41 %) → +2.40 ms (+46 %) | 341.2 MiB → 349.0 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1304.8 → 1410.9 | 0.77 ms → 0.67 ms | 1.34 ms → 1.23 ms   | 111.5 MiB → 113.3 MiB |
| Node.js | Native | 4           | 400      | 2678.3 → 2726.5 | 1.36 ms → 1.31 ms | 3.32 ms → 3.58 ms   | 116.7 MiB → 116.8 MiB |
| Node.js | Native | 16          | 400      | 3237.7 → 3224.2 | 4.87 ms → 4.66 ms | 10.0 ms → 10.3 ms   | 116.8 MiB → 119.0 MiB |
| Node.js | Native | 64          | 640      | 3348.8 → 3262.9 | 16.6 ms → 18.5 ms | 34.9 ms → 36.1 ms   | 135.2 MiB → 135.7 MiB |
| Node.js | WASM   | 1           | 400      | 788.9 → 779.1   | 0.99 ms → 0.99 ms | 2.93 ms → 2.82 ms   | 156.8 MiB → 158.1 MiB |
| Node.js | WASM   | 4           | 400      | 819.6 → 787.6   | 3.97 ms → 4.07 ms | 11.1 ms → 10.9 ms   | 150.0 MiB → 154.0 MiB |
| Node.js | WASM   | 16          | 400      | 902.9 → 804.7   | 16.4 ms → 16.8 ms | 32.4 ms → 70.3 ms   | 153.6 MiB → 162.1 MiB |
| Node.js | WASM   | 64          | 640      | 880.6 → 880.0   | 62.5 ms → 63.1 ms | 144.3 ms → 152.1 ms | 173.6 MiB → 173.1 MiB |
| Bun     | Native | 1           | 400      | 1169.0 → 1223.8 | 0.75 ms → 0.72 ms | 2.35 ms → 2.22 ms   | 86.5 MiB → 86.0 MiB   |
| Bun     | Native | 4           | 400      | 2374.9 → 2431.5 | 1.50 ms → 1.36 ms | 3.80 ms → 4.06 ms   | 92.7 MiB → 90.7 MiB   |
| Bun     | Native | 16          | 400      | 2727.9 → 2922.3 | 5.03 ms → 5.00 ms | 12.3 ms → 11.8 ms   | 94.0 MiB → 94.1 MiB   |
| Bun     | Native | 64          | 640      | 3121.3 → 3198.0 | 20.2 ms → 18.3 ms | 39.2 ms → 37.1 ms   | 103.4 MiB → 106.9 MiB |
| Bun     | WASM   | 1           | 400      | 803.9 → 813.2   | 1.05 ms → 1.05 ms | 4.45 ms → 3.62 ms   | 132.9 MiB → 141.0 MiB |
| Bun     | WASM   | 4           | 400      | 860.1 → 827.8   | 4.08 ms → 4.24 ms | 10.3 ms → 12.2 ms   | 135.1 MiB → 139.1 MiB |
| Bun     | WASM   | 16          | 400      | 848.9 → 873.5   | 16.3 ms → 15.5 ms | 34.5 ms → 37.3 ms   | 140.7 MiB → 145.2 MiB |
| Bun     | WASM   | 64          | 640      | 941.7 → 957.3   | 64.9 ms → 59.9 ms | 111.8 ms → 122.2 ms | 148.7 MiB → 148.1 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1645.9 ms → 1651.5 ms | 1666.7 ms → 1700.2 ms | 0.61 → 0.61 | – → –       | 1.43 GiB → 1.43 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3073.9 ms → 3088.2 ms | 3104.5 ms → 3112.1 ms | 0.33 → 0.32 | – → –       | 1.75 GiB → 1.75 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1710.1 ms → 1607.3 ms | 1714.1 ms → 1674.1 ms | 0.58 → 0.62 | – → –       | 1.32 GiB → 1.33 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3019.9 ms → 3058.1 ms | 3079.3 ms → 3058.2 ms | 0.33 → 0.33 | – → –       | 1.48 GiB → 1.49 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 273.0 ms → 271.9 ms | 277.9 ms → 276.4 ms | 3.74 → 3.66 | 617.5 ms → 677.5 ms   | 294.1 MiB → 296.8 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 403.1 ms → 390.7 ms | 408.0 ms → 396.0 ms | 2.46 → 2.55 | 1152.1 ms → 1156.1 ms | 278.9 MiB → 282.6 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 266.9 ms → 264.7 ms | 294.7 ms → 269.2 ms | 3.82 → 3.63 | 426.3 ms → 424.1 ms   | 250.5 MiB → 249.8 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 369.7 ms → 367.1 ms | 373.9 ms → 376.3 ms | 2.70 → 2.78 | 769.6 ms → 785.9 ms   | 230.1 MiB → 233.1 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.12 ms → 2.18 ms | 3.77 ms → 3.92 ms | 6.80 ms → 6.61 ms | 2274.0 → 2276.8 | 147.9 MiB → 149.4 MiB |
| Node.js | WASM   | 8           | 10.3 ms → 9.61 ms | 19.5 ms → 19.1 ms | 19.5 ms → 19.0 ms | 780.5 → 800.1   | 168.2 MiB → 175.4 MiB |
| Bun     | Native | 8           | 3.59 ms → 3.77 ms | 5.57 ms → 5.88 ms | 7.47 ms → 7.44 ms | 2011.7 → 2022.7 | 96.6 MiB → 96.7 MiB   |
| Bun     | WASM   | 8           | 9.09 ms → 9.20 ms | 17.5 ms → 16.5 ms | 17.4 ms → 17.1 ms | 880.6 → 903.6   | 136.1 MiB → 137.4 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread          |
| ------- | ---------------- | ----------------- | ------ | --------------- |
| Node.js | Timer drift p99  | 2.12 ms → 2.18 ms | +2.9%  | -6.8% to +20.7% |
| Node.js | PDFs/s           | 2274.0 → 2276.8   | 0.0%   | -4.3% to +4.0%  |
| Node.js | CPU per PDF      | 1.46 ms → 1.41 ms | -3.2%  | -3.3% to -2.3%  |
| Node.js | CPU cores in use | 3.32 → 3.22       | -3.2%  | -6.9% to +0.6%  |
| Bun     | Timer drift p99  | 3.59 ms → 3.77 ms | +6.1%  | -3.4% to +8.0%  |
| Bun     | PDFs/s           | 2011.7 → 2022.7   | +0.9%  | -1.8% to +2.6%  |
| Bun     | CPU per PDF      | 1.49 ms → 1.46 ms | -2.2%  | -3.2% to -1.2%  |
| Bun     | CPU cores in use | 3.02 → 2.98       | -0.7%  | -4.0% to -0.4%  |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 208 / 241 ms   | 328 / 371 ms    | 297 / 324 ms     | 244 / 254 ms   |
| 100-page text report                        | 226 / 238 ms   | 444 / 475 ms    | 305 / 327 ms     | 248 / 273 ms   |
| 500-page statement                          | 259 / 284 ms   | 454 / 475 ms    | 331 / 350 ms     | 266 / 275 ms   |
| 100-page text report by pdfmake             | 273 / 304 ms   | 459 / 525 ms    | 335 / 372 ms     | 301 / 316 ms   |
| 1-page invoice, 10 Mbit/s                   | 634 / 643 ms   | 366 / 378 ms    | 828 / 841 ms     | 704 / 711 ms   |
| 100-page text report, 10 Mbit/s             | 783 / 793 ms   | 502 / 523 ms    | 1035 / 1043 ms   | 905 / 913 ms   |
| 500-page statement, 10 Mbit/s               | 851 / 856 ms   | 1560 / 1578 ms  | 1163 / 1172 ms   | 1043 / 1053 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1207 / 1220 ms | 804 / 820 ms    | 1486 / 1495 ms   | 1370 / 1386 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 564 / 575 ms   | –               | 745 / 762 ms     | 638 / 646 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 783 / 806 ms   | –               | 1072 / 1094 ms   | 974 / 983 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 219 / 248 ms   | 385 / 433 ms    | 310 / 328 ms     | 276 / 282 ms   |
| 500-page statement, 10 Mbit/s, second visit | 505 / 532 ms   | 1587 / 1594 ms  | 648 / 667 ms     | 605 / 622 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 6.7 / 7.2 ms   | 8.8 / 9.0 ms   |
| 100-page text report, 200%            | 14.2 / 15.0 ms | 12.6 / 12.7 ms |
| 500-page statement, 100%              | 6.1 / 6.3 ms   | 9.0 / 9.2 ms   |
| 500-page statement, 200%              | 13.6 / 13.7 ms | 11.9 / 12.3 ms |
| 100-page text report by pdfmake, 100% | 10.1 / 10.3 ms | 15.8 / 16.7 ms |
| 100-page text report by pdfmake, 200% | 18.0 / 18.1 ms | 18.2 / 20.0 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.3 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.3 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.4.0, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.3 values were themselves projected onto the published v1.3.2 run. [Published v1.3.3 results](https://github.com/RentnerKev/RentnerPDF/blob/63a944a378c7b1faecd146065ba58e14b21d5b91/README.md#performance)

| Focus area                                          | Published v1.3.3         | Re-measured v1.3.3       | Factors        | Projected v1.4.0         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1846.5 docs/s, 126.4 MiB | 1885.5 docs/s, 137.0 MiB | ×0.979, ×0.923 | 1851.5 docs/s, 127.1 MiB |
| HTTP invoice server, timer drift p99                | 0.93 ms at 3839.4 PDFs/s | 2.12 ms at 2274.0 PDFs/s | ×0.440, ×1.688 | 0.96 ms at 3837.9 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 250.0 ms, 315.5 MiB      | 273.0 ms, 294.1 MiB      | ×0.916, ×1.073 | 249.0 ms, 318.4 MiB      |
| 100-page text report                                | 30.7 ms, 185.3 MiB       | 29.9 ms, 179.2 MiB       | ×1.027, ×1.034 | 31.2 ms, 185.3 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.3 (UTC) | v1.4.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S11            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6973P-C (4 available cores)        | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 52324899049 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
