# RentnerPDF v1.2.0 vs v1.1.0 benchmarks

Each measurement reads **v1.1.0 → v1.2.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.1.0 (`10a3275`)](https://github.com/RentnerKev/RentnerPDF/commit/10a3275032e6b77fc700ed0e0f7b36978439a7c2) · [v1.2.0 (`b45e162`)](https://github.com/RentnerKev/RentnerPDF/commit/b45e1624f9ac1a08aa856d708740d1a4ba2d8fc6) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48043834781) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) combines the v1.2.0 focus results from this report with the RentnerPDF, pdfmake and React-PDF results previously published on December 6. The comparison spans two runner sessions and Node.js versions. [Previous README](https://github.com/RentnerKev/RentnerPDF/blob/b86b34182e6e2ea1fbe2128dea5d8b86a2252125/README.md#performance) · [December 6 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591) · [December 8 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/48043834781)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.32 ms → 0.13 ms | 0.40 ms → 0.18 ms | 3029.4 → 7002.1 | 228.6 ms → 234.9 ms | 157.8 MiB → 157.6 MiB | 6.7 KiB → 6.6 KiB |
| Node.js | WASM   | 0.40 ms → 0.14 ms | 0.77 ms → 0.25 ms | 2334.2 → 6290.8 | 373.4 ms → 329.7 ms | 222.6 MiB → 195.7 MiB | 6.7 KiB → 6.6 KiB |
| Bun     | Native | 0.32 ms → 0.11 ms | 0.44 ms → 0.16 ms | 2988.6 → 5983.2 | 63.7 ms → 63.8 ms   | 94.1 MiB → 92.4 MiB   | 6.7 KiB → 6.6 KiB |
| Bun     | WASM   | 0.36 ms → 0.12 ms | 0.61 ms → 0.23 ms | 2540.7 → 6734.2 | 153.3 ms → 146.5 ms | 191.7 MiB → 200.2 MiB | 6.7 KiB → 6.6 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 2.08 ms → 1.25 ms | 2.37 ms → 1.52 ms | 482.9 → 776.6 | 236.9 ms → 235.3 ms | 154.4 MiB → 149.6 MiB | 24.8 KiB → 24.7 KiB |
| Node.js | WASM   | 2.82 ms → 1.67 ms | 5.00 ms → 2.84 ms | 353.4 → 596.7 | 408.8 ms → 377.7 ms | 208.9 MiB → 198.9 MiB | 24.8 KiB → 24.7 KiB |
| Bun     | Native | 2.02 ms → 1.19 ms | 2.35 ms → 1.43 ms | 489.6 → 824.7 | 69.5 ms → 67.9 ms   | 119.9 MiB → 103.3 MiB | 24.9 KiB → 24.9 KiB |
| Bun     | WASM   | 2.52 ms → 1.56 ms | 4.78 ms → 3.12 ms | 398.1 → 633.1 | 179.5 ms → 163.7 ms | 218.3 MiB → 189.5 MiB | 24.9 KiB → 24.9 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 107.0 ms → 95.5 ms  | 108.6 ms → 98.0 ms  | 9.28 → 10.5 | 349.3 ms → 331.5 ms | 204.1 MiB → 202.7 MiB | 311.1 KiB → 334.0 KiB |
| Node.js | WASM   | 185.5 ms → 180.7 ms | 192.5 ms → 182.5 ms | 5.52 → 5.61 | 669.5 ms → 600.1 ms | 247.5 MiB → 236.9 MiB | 311.1 KiB → 334.0 KiB |
| Bun     | Native | 106.4 ms → 95.4 ms  | 108.9 ms → 96.8 ms  | 9.42 → 10.6 | 182.6 ms → 170.1 ms | 123.1 MiB → 120.5 MiB | 311.1 KiB → 334.0 KiB |
| Bun     | WASM   | 171.1 ms → 155.8 ms | 187.9 ms → 161.6 ms | 6.20 → 6.59 | 428.8 ms → 406.0 ms | 220.6 MiB → 195.4 MiB | 311.1 KiB → 334.0 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 246.6 ms → 201.2 ms | 252.2 ms → 203.2 ms | 3.85 → 5.01 | 482.9 ms → 440.2 ms | 267.7 MiB → 218.5 MiB | 708.6 KiB → 719.9 KiB |
| Node.js | WASM   | 341.0 ms → 297.7 ms | 342.2 ms → 300.8 ms | 2.93 → 3.40 | 816.8 ms → 689.1 ms | 253.8 MiB → 221.2 MiB | 708.6 KiB → 719.9 KiB |
| Bun     | Native | 240.8 ms → 199.5 ms | 244.6 ms → 212.4 ms | 4.17 → 5.02 | 353.2 ms → 313.8 ms | 220.0 MiB → 180.1 MiB | 708.6 KiB → 719.9 KiB |
| Bun     | WASM   | 316.2 ms → 262.1 ms | 323.4 ms → 263.2 ms | 3.19 → 3.78 | 638.6 ms → 587.6 ms | 224.3 MiB → 221.5 MiB | 708.6 KiB → 719.9 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 2.25 ms → 1.75 ms | 2.87 ms → 2.42 ms | 425.1 → 568.4 | 247.7 ms → 250.4 ms | 212.1 MiB → 205.2 MiB | 961.4 KiB → 965.7 KiB |
| Node.js | WASM   | 3.31 ms → 2.56 ms | 6.30 ms → 4.63 ms | 295.0 → 387.3 | 454.4 ms → 425.8 ms | 260.0 MiB → 256.1 MiB | 961.4 KiB → 965.7 KiB |
| Bun     | Native | 2.21 ms → 1.70 ms | 3.00 ms → 2.47 ms | 429.4 → 529.9 | 80.8 ms → 80.5 ms   | 155.8 MiB → 155.1 MiB | 961.4 KiB → 965.7 KiB |
| Bun     | WASM   | 3.48 ms → 2.62 ms | 7.13 ms → 5.66 ms | 275.6 → 371.6 | 234.6 ms → 206.0 ms | 241.3 MiB → 227.0 MiB | 961.4 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.34 ms → 0.51 ms | 1.53 ms → 0.59 ms | 701.4 → 1977.0 | 264.0 ms → 237.2 ms | 152.4 MiB → 169.4 MiB | 25.1 KiB → 24.8 KiB |
| Node.js | WASM   | 1.82 ms → 0.67 ms | 3.03 ms → 1.25 ms | 548.7 → 1439.3 | 393.3 ms → 332.5 ms | 224.0 MiB → 204.5 MiB | 25.1 KiB → 24.8 KiB |
| Bun     | Native | 1.29 ms → 0.48 ms | 1.71 ms → 0.66 ms | 756.8 → 2021.7 | 65.1 ms → 65.1 ms   | 95.2 MiB → 96.9 MiB   | 25.1 KiB → 24.8 KiB |
| Bun     | WASM   | 1.75 ms → 0.72 ms | 2.75 ms → 1.16 ms | 561.0 → 1427.9 | 163.9 ms → 176.2 ms | 195.1 MiB → 181.1 MiB | 25.1 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.86 ms → 0.59 ms | 1.01 ms → 0.73 ms | 1142.8 → 1805.4 | 234.5 ms → 229.1 ms | 151.8 MiB → 147.6 MiB | 9.8 KiB → 9.7 KiB |
| Node.js | WASM   | 1.11 ms → 0.68 ms | 2.24 ms → 1.41 ms | 885.4 → 1419.7  | 385.7 ms → 364.7 ms | 216.7 MiB → 193.9 MiB | 9.8 KiB → 9.7 KiB |
| Bun     | Native | 0.81 ms → 0.50 ms | 1.00 ms → 0.60 ms | 1200.1 → 1868.8 | 67.4 ms → 68.4 ms   | 114.4 MiB → 94.7 MiB  | 9.8 KiB → 9.7 KiB |
| Bun     | WASM   | 1.03 ms → 0.65 ms | 2.00 ms → 1.41 ms | 902.6 → 1513.6  | 171.0 ms → 159.9 ms | 218.2 MiB → 210.7 MiB | 9.8 KiB → 9.7 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 570.0 → 649.5   | 2.23 ms → 1.79 ms | 118.5 MiB → 116.1 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 970.5 → 1118.1  | 2.21 ms → 1.93 ms | 132.0 MiB → 126.4 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1259.4 → 1389.2 | 2.56 ms → 2.28 ms | 145.2 MiB → 139.9 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1445.8 → 1550.4 | 2.65 ms → 2.37 ms | 147.5 MiB → 145.8 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1448.0 → 1579.6 | 2.70 ms → 2.44 ms | 167.3 MiB → 166.2 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1218.4 → 1479.1 | 2.46 ms → 2.18 ms | 204.6 MiB → 206.1 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 404.9 → 444.9   | 3.64 ms → 3.20 ms | 218.7 MiB → 188.1 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 707.0 → 763.3   | 3.83 ms → 3.48 ms | 261.2 MiB → 230.1 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 817.8 → 885.6   | 4.86 ms → 4.49 ms | 366.7 MiB → 326.2 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 767.3 → 735.1   | 5.18 ms → 5.41 ms | 541.7 MiB → 456.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 642.3 → 761.7   | 6.15 ms → 5.22 ms | 879.0 MiB → 777.8 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1119.1 → 1201.9 | 3.55 ms → 3.30 ms | 380.9 MiB → 344.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 564.6 → 653.4   | 2.33 ms → 1.87 ms | 91.2 MiB → 94.5 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 957.9 → 1056.3  | 2.31 ms → 2.12 ms | 113.3 MiB → 101.9 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1268.2 → 1375.0 | 2.61 ms → 2.38 ms | 113.3 MiB → 102.2 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1396.7 → 1545.6 | 2.74 ms → 2.44 ms | 115.1 MiB → 103.0 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1418.2 → 1570.7 | 2.75 ms → 2.44 ms | 113.4 MiB → 105.9 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1233.8 → 1491.7 | 2.43 ms → 2.20 ms | 113.3 MiB → 102.0 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 431.2 → 453.1   | 4.16 ms → 3.90 ms | 219.3 MiB → 184.4 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 544.7 → 577.6   | 6.28 ms → 6.02 ms | 289.1 MiB → 265.2 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 470.7 → 490.7   | 8.41 ms → 8.10 ms | 369.8 MiB → 381.2 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 389.5 → 428.3   | 10.1 ms → 9.27 ms | 514.6 MiB → 493.5 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 348.9 → 419.7   | 11.4 ms → 9.49 ms | 902.8 MiB → 755.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 906.2 → 969.8   | 4.36 ms → 4.08 ms | 423.6 MiB → 391.9 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50        | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ------------------ | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 589.7 → 982.2   | 1.66 ms → 0.98 ms  | 2.28 ms → 1.44 ms   | 114.3 MiB → 113.1 MiB |
| Node.js | Native | 4           | 400      | 1325.7 → 1905.7 | 2.88 ms → 2.00 ms  | 5.94 ms → 4.56 ms   | 125.3 MiB → 120.6 MiB |
| Node.js | Native | 16          | 400      | 1505.7 → 2155.4 | 10.2 ms → 6.80 ms  | 16.9 ms → 13.5 ms   | 137.4 MiB → 133.9 MiB |
| Node.js | Native | 64          | 640      | 1450.5 → 2148.7 | 41.3 ms → 27.6 ms  | 57.0 ms → 51.1 ms   | 166.2 MiB → 162.0 MiB |
| Node.js | WASM   | 1           | 400      | 412.0 → 595.7   | 2.18 ms → 1.36 ms  | 4.07 ms → 3.88 ms   | 171.0 MiB → 168.1 MiB |
| Node.js | WASM   | 4           | 400      | 400.5 → 612.3   | 8.95 ms → 5.67 ms  | 23.4 ms → 17.1 ms   | 173.8 MiB → 164.5 MiB |
| Node.js | WASM   | 16          | 400      | 390.7 → 615.7   | 35.9 ms → 22.3 ms  | 104.3 ms → 66.1 ms  | 170.2 MiB → 155.8 MiB |
| Node.js | WASM   | 64          | 640      | 413.6 → 649.1   | 143.0 ms → 90.8 ms | 220.8 ms → 149.9 ms | 187.9 MiB → 195.9 MiB |
| Bun     | Native | 1           | 400      | 593.7 → 967.7   | 1.61 ms → 0.96 ms  | 2.48 ms → 2.01 ms   | 113.3 MiB → 110.2 MiB |
| Bun     | Native | 4           | 400      | 1252.8 → 1761.5 | 2.88 ms → 2.02 ms  | 7.41 ms → 6.00 ms   | 113.3 MiB → 110.2 MiB |
| Bun     | Native | 16          | 400      | 1322.0 → 1818.4 | 11.6 ms → 8.46 ms  | 19.7 ms → 17.2 ms   | 113.3 MiB → 112.7 MiB |
| Bun     | Native | 64          | 640      | 1460.4 → 2118.4 | 40.0 ms → 26.7 ms  | 54.1 ms → 49.1 ms   | 113.3 MiB → 114.0 MiB |
| Bun     | WASM   | 1           | 400      | 415.1 → 618.6   | 2.01 ms → 1.23 ms  | 6.54 ms → 4.94 ms   | 195.8 MiB → 180.9 MiB |
| Bun     | WASM   | 4           | 400      | 419.8 → 623.3   | 8.42 ms → 5.41 ms  | 15.2 ms → 14.0 ms   | 200.2 MiB → 204.5 MiB |
| Bun     | WASM   | 16          | 400      | 404.4 → 605.1   | 33.8 ms → 20.9 ms  | 87.5 ms → 60.9 ms   | 204.1 MiB → 186.9 MiB |
| Bun     | WASM   | 64          | 640      | 440.4 → 669.3   | 130.7 ms → 86.3 ms | 258.7 ms → 177.0 ms | 197.9 MiB → 197.7 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 4389.9 ms → 4031.5 ms | 4389.9 ms → 4031.5 ms | 0.23 → 0.25 | – → –       | 1.45 GiB → 1.44 GiB | 14.4 MiB → 15.6 MiB |
| Node.js | WASM   | 7455.9 ms → 7157.4 ms | 7455.9 ms → 7157.4 ms | 0.13 → 0.14 | – → –       | 1.39 GiB → 1.39 GiB | 14.4 MiB → 15.6 MiB |
| Bun     | Native | 4368.8 ms → 4022.2 ms | 4368.8 ms → 4022.2 ms | 0.23 → 0.25 | – → –       | 1.38 GiB → 1.37 GiB | 14.4 MiB → 15.6 MiB |
| Bun     | WASM   | 6683.8 ms → 6237.3 ms | 6683.8 ms → 6237.3 ms | 0.15 → 0.16 | – → –       | 1.37 GiB → 1.34 GiB | 14.4 MiB → 15.6 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 613.5 ms → 554.8 ms | 614.9 ms → 563.8 ms | 1.62 → 1.84 | 956.3 ms → 835.1 ms   | 425.8 MiB → 338.9 MiB | 1.7 MiB → 1.7 MiB |
| Node.js | WASM   | 883.0 ms → 768.5 ms | 883.7 ms → 777.3 ms | 1.14 → 1.32 | 1738.4 ms → 1463.9 ms | 358.4 MiB → 301.8 MiB | 1.7 MiB → 1.7 MiB |
| Bun     | Native | 619.8 ms → 547.9 ms | 649.5 ms → 551.3 ms | 1.65 → 1.83 | 830.5 ms → 713.7 ms   | 388.9 MiB → 302.6 MiB | 1.7 MiB → 1.7 MiB |
| Bun     | WASM   | 799.9 ms → 689.2 ms | 803.0 ms → 693.1 ms | 1.23 → 1.48 | 1184.0 ms → 1070.6 ms | 320.6 MiB → 300.7 MiB | 1.7 MiB → 1.7 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 3.14 ms → 2.55 ms | 5.80 ms → 4.78 ms | 11.1 ms → 8.33 ms | 1337.7 → 2069.4 | 210.0 MiB → 260.3 MiB |
| Node.js | WASM   | 8           | 17.3 ms → 10.7 ms | 31.2 ms → 21.1 ms | 33.5 ms → 21.2 ms | 446.5 → 711.9   | 179.0 MiB → 183.5 MiB |
| Bun     | Native | 8           | 4.43 ms → 3.12 ms | 5.98 ms → 5.29 ms | 11.3 ms → 7.57 ms | 1304.3 → 1971.6 | 103.7 MiB → 99.7 MiB  |
| Bun     | WASM   | 8           | 16.9 ms → 10.1 ms | 29.4 ms → 20.0 ms | 30.9 ms → 19.2 ms | 489.3 → 793.3   | 184.7 MiB → 173.6 MiB |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.1.0 (UTC) | v1.2.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S8, S9         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 48043834781 --pattern 'benchmark-results-*' --dir benchmark-pairs
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-pairs/* --readme README.md
```
