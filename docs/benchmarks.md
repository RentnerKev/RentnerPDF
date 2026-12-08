# RentnerPDF v1.2.0 vs v1.1.0 benchmarks

Each measurement reads **v1.1.0 → v1.2.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.1.0 (`10a3275`)](https://github.com/RentnerKev/RentnerPDF/commit/10a3275032e6b77fc700ed0e0f7b36978439a7c2) · [v1.2.0 (`0c2b3f6`)](https://github.com/RentnerKev/RentnerPDF/commit/0c2b3f61826b3749c2d2a24a9c8c3701c7603b99) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48047070365) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.23 ms → 0.07 ms | 0.39 ms → 0.08 ms | 3803.7 → 14882.9 | 164.5 ms → 165.3 ms | 158.5 MiB → 161.7 MiB | 6.7 KiB → 6.6 KiB |
| Node.js | WASM   | 0.29 ms → 0.05 ms | 0.62 ms → 0.09 ms | 3224.4 → 16758.3 | 273.2 ms → 240.7 ms | 226.3 MiB → 205.6 MiB | 6.7 KiB → 6.6 KiB |
| Bun     | Native | 0.21 ms → 0.06 ms | 0.31 ms → 0.08 ms | 4175.6 → 16514.8 | 49.1 ms → 44.1 ms   | 94.3 MiB → 95.2 MiB   | 6.7 KiB → 6.6 KiB |
| Bun     | WASM   | 0.26 ms → 0.05 ms | 0.52 ms → 0.12 ms | 3685.4 → 17346.0 | 102.5 ms → 93.2 ms  | 186.5 MiB → 214.8 MiB | 6.7 KiB → 6.6 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.72 ms → 1.04 ms | 1.98 ms → 1.21 ms | 573.8 → 983.7  | 169.8 ms → 169.8 ms | 153.2 MiB → 149.2 MiB | 24.8 KiB → 24.7 KiB |
| Node.js | WASM   | 2.07 ms → 1.22 ms | 3.06 ms → 1.91 ms | 462.8 → 796.3  | 294.4 ms → 278.8 ms | 196.2 MiB → 210.2 MiB | 24.8 KiB → 24.7 KiB |
| Bun     | Native | 1.66 ms → 0.98 ms | 1.91 ms → 1.23 ms | 592.4 → 1037.9 | 48.8 ms → 48.5 ms   | 139.8 MiB → 105.4 MiB | 24.9 KiB → 24.9 KiB |
| Bun     | WASM   | 2.01 ms → 1.20 ms | 3.64 ms → 2.20 ms | 497.0 → 812.1  | 122.5 ms → 113.1 ms | 206.7 MiB → 200.0 MiB | 24.9 KiB → 24.9 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 101.4 ms → 94.5 ms  | 102.1 ms → 97.4 ms  | 9.83 → 10.7 | 275.7 ms → 270.9 ms | 205.9 MiB → 200.3 MiB | 311.1 KiB → 334.0 KiB |
| Node.js | WASM   | 131.0 ms → 119.9 ms | 132.1 ms → 120.8 ms | 7.76 → 8.36 | 470.7 ms → 428.9 ms | 246.7 MiB → 235.9 MiB | 311.1 KiB → 334.0 KiB |
| Bun     | Native | 100.7 ms → 96.8 ms  | 102.2 ms → 98.2 ms  | 9.97 → 10.3 | 153.1 ms → 149.2 ms | 139.8 MiB → 118.8 MiB | 311.1 KiB → 334.0 KiB |
| Bun     | WASM   | 126.6 ms → 116.4 ms | 132.4 ms → 120.6 ms | 8.11 → 8.71 | 307.1 ms → 290.1 ms | 231.7 MiB → 195.0 MiB | 311.1 KiB → 334.0 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median          | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | -------------------- | --------------------- | --------------------- |
| Node.js | Native | 294.9 ms → 250.0 ms | 300.5 ms → 254.5 ms | 3.36 → 4.01 | 598.3 ms → 558.4 ms  | 256.0 MiB → 221.8 MiB | 708.6 KiB → 719.9 KiB |
| Node.js | WASM   | 433.1 ms → 380.4 ms | 435.5 ms → 383.6 ms | 2.32 → 2.64 | 1066.7 ms → 885.1 ms | 252.0 MiB → 228.3 MiB | 708.6 KiB → 719.9 KiB |
| Bun     | Native | 312.2 ms → 250.1 ms | 323.3 ms → 253.0 ms | 3.14 → 4.03 | 453.4 ms → 388.2 ms  | 223.1 MiB → 177.6 MiB | 708.6 KiB → 719.9 KiB |
| Bun     | WASM   | 395.7 ms → 339.7 ms | 419.6 ms → 343.6 ms | 2.51 → 2.95 | 812.0 ms → 734.1 ms  | 213.6 MiB → 222.9 MiB | 708.6 KiB → 719.9 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 2.28 ms → 1.85 ms | 2.69 ms → 2.36 ms | 446.4 → 566.6 | 180.4 ms → 180.1 ms | 210.0 MiB → 204.0 MiB | 961.4 KiB → 965.7 KiB |
| Node.js | WASM   | 2.56 ms → 2.11 ms | 4.05 ms → 2.93 ms | 390.3 → 471.8 | 325.5 ms → 297.9 ms | 280.6 MiB → 261.1 MiB | 961.4 KiB → 965.7 KiB |
| Bun     | Native | 2.18 ms → 1.92 ms | 2.68 ms → 2.58 ms | 439.6 → 495.2 | 58.1 ms → 54.8 ms   | 158.7 MiB → 157.3 MiB | 961.4 KiB → 965.7 KiB |
| Bun     | WASM   | 2.59 ms → 2.14 ms | 4.41 ms → 3.60 ms | 386.1 → 459.0 | 159.2 ms → 146.9 ms | 255.0 MiB → 244.7 MiB | 961.4 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.39 ms → 0.53 ms | 1.47 ms → 0.60 ms | 706.7 → 1792.4 | 250.0 ms → 235.1 ms | 161.8 MiB → 169.9 MiB | 25.1 KiB → 24.8 KiB |
| Node.js | WASM   | 1.84 ms → 0.68 ms | 3.43 ms → 1.48 ms | 540.2 → 1472.1 | 407.0 ms → 335.8 ms | 212.3 MiB → 190.7 MiB | 25.1 KiB → 24.8 KiB |
| Bun     | Native | 1.33 ms → 0.50 ms | 1.80 ms → 0.59 ms | 743.9 → 1970.2 | 72.8 ms → 66.3 ms   | 93.4 MiB → 96.4 MiB   | 25.1 KiB → 24.8 KiB |
| Bun     | WASM   | 1.71 ms → 0.71 ms | 2.71 ms → 1.15 ms | 569.5 → 1407.7 | 198.7 ms → 150.0 ms | 186.0 MiB → 188.2 MiB | 25.1 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.88 ms → 0.58 ms | 1.06 ms → 0.69 ms | 1082.5 → 1732.4 | 234.5 ms → 233.8 ms | 151.5 MiB → 149.4 MiB | 9.8 KiB → 9.7 KiB |
| Node.js | WASM   | 1.13 ms → 0.68 ms | 2.21 ms → 1.45 ms | 859.4 → 1411.0  | 417.1 ms → 368.8 ms | 213.2 MiB → 196.0 MiB | 9.8 KiB → 9.7 KiB |
| Bun     | Native | 0.84 ms → 0.50 ms | 0.97 ms → 0.66 ms | 1152.9 → 1879.9 | 69.5 ms → 65.7 ms   | 111.5 MiB → 97.4 MiB  | 9.8 KiB → 9.7 KiB |
| Bun     | WASM   | 1.02 ms → 0.64 ms | 2.02 ms → 1.35 ms | 882.7 → 1420.9  | 170.7 ms → 156.1 ms | 208.2 MiB → 202.1 MiB | 9.8 KiB → 9.7 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice    | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 538.9 → 625.7   | 2.24 ms → 1.83 ms  | 117.6 MiB → 116.8 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 924.2 → 1021.1  | 2.25 ms → 2.04 ms  | 129.0 MiB → 131.1 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1107.3 → 1271.2 | 2.91 ms → 2.54 ms  | 144.1 MiB → 140.3 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1373.8 → 1458.6 | 2.82 ms → 2.62 ms  | 147.2 MiB → 143.6 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1330.0 → 1406.4 | 2.96 ms → 2.76 ms  | 163.8 MiB → 160.1 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1111.6 → 1276.2 | 2.72 ms → 2.58 ms  | 197.0 MiB → 192.0 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 422.9 → 465.6   | 3.48 ms → 3.11 ms  | 208.0 MiB → 189.0 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 728.4 → 805.1   | 3.76 ms → 3.43 ms  | 248.8 MiB → 227.5 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 864.6 → 924.8   | 4.61 ms → 4.31 ms  | 338.5 MiB → 325.2 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 799.6 → 899.8   | 4.97 ms → 4.43 ms  | 532.4 MiB → 449.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 678.6 → 752.1   | 5.86 ms → 5.31 ms  | 894.6 MiB → 785.9 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1184.4 → 1304.1 | 3.36 ms → 3.05 ms  | 367.7 MiB → 357.6 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 546.2 → 623.9   | 2.31 ms → 1.94 ms  | 93.6 MiB → 95.5 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 935.6 → 1026.2  | 2.29 ms → 2.13 ms  | 111.0 MiB → 97.9 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 1081.5 → 1187.6 | 3.10 ms → 2.80 ms  | 111.0 MiB → 101.1 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1248.2 → 1415.2 | 3.05 ms → 2.68 ms  | 113.9 MiB → 111.2 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1300.0 → 1414.6 | 3.04 ms → 2.75 ms  | 118.7 MiB → 109.9 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1135.9 → 1275.3 | 2.72 ms → 2.62 ms  | 111.0 MiB → 105.6 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 423.5 → 465.2   | 4.19 ms → 3.85 ms  | 218.7 MiB → 189.6 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 525.9 → 596.1   | 6.33 ms → 5.85 ms  | 296.8 MiB → 258.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 475.6 → 532.0   | 8.36 ms → 7.47 ms  | 393.8 MiB → 366.8 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 476.4 → 515.4   | 8.35 ms → 7.71 ms  | 507.5 MiB → 468.5 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 451.0 → 398.5   | 8.84 ms → 10.00 ms | 852.6 MiB → 769.5 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 981.2 → 1050.7  | 4.06 ms → 3.78 ms  | 401.0 MiB → 370.4 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50        | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ------------------ | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 560.9 → 972.5   | 1.77 ms → 0.99 ms  | 2.06 ms → 1.47 ms   | 115.3 MiB → 113.6 MiB |
| Node.js | Native | 4           | 400      | 1207.4 → 1520.7 | 3.16 ms → 2.57 ms  | 6.01 ms → 4.79 ms   | 125.6 MiB → 120.6 MiB |
| Node.js | Native | 16          | 400      | 1410.5 → 1732.6 | 10.8 ms → 8.81 ms  | 18.1 ms → 17.1 ms   | 137.3 MiB → 132.8 MiB |
| Node.js | Native | 64          | 640      | 1370.9 → 1806.8 | 44.4 ms → 33.0 ms  | 53.2 ms → 51.0 ms   | 158.2 MiB → 163.9 MiB |
| Node.js | WASM   | 1           | 400      | 419.6 → 685.8   | 2.13 ms → 1.30 ms  | 9.51 ms → 2.57 ms   | 178.7 MiB → 164.6 MiB |
| Node.js | WASM   | 4           | 400      | 406.7 → 653.1   | 8.71 ms → 5.32 ms  | 21.1 ms → 15.3 ms   | 167.5 MiB → 158.9 MiB |
| Node.js | WASM   | 16          | 400      | 414.8 → 659.1   | 34.0 ms → 21.3 ms  | 81.5 ms → 66.9 ms   | 179.7 MiB → 164.3 MiB |
| Node.js | WASM   | 64          | 640      | 430.6 → 679.3   | 138.3 ms → 83.6 ms | 210.3 ms → 155.5 ms | 199.9 MiB → 198.2 MiB |
| Bun     | Native | 1           | 400      | 567.2 → 918.1   | 1.72 ms → 1.03 ms  | 2.70 ms → 1.94 ms   | 111.0 MiB → 112.0 MiB |
| Bun     | Native | 4           | 400      | 1107.5 → 1525.3 | 3.39 ms → 2.48 ms  | 7.75 ms → 6.20 ms   | 111.0 MiB → 112.1 MiB |
| Bun     | Native | 16          | 400      | 1252.0 → 1580.3 | 11.9 ms → 9.45 ms  | 21.4 ms → 19.3 ms   | 113.9 MiB → 112.1 MiB |
| Bun     | Native | 64          | 640      | 1306.0 → 1827.8 | 46.2 ms → 32.9 ms  | 61.8 ms → 45.6 ms   | 111.0 MiB → 112.1 MiB |
| Bun     | WASM   | 1           | 400      | 415.8 → 610.1   | 2.07 ms → 1.25 ms  | 3.59 ms → 5.03 ms   | 203.8 MiB → 180.8 MiB |
| Bun     | WASM   | 4           | 400      | 415.6 → 624.4   | 8.11 ms → 5.08 ms  | 23.2 ms → 17.3 ms   | 203.6 MiB → 176.3 MiB |
| Bun     | WASM   | 16          | 400      | 416.0 → 641.6   | 34.2 ms → 20.9 ms  | 61.8 ms → 39.5 ms   | 216.9 MiB → 193.1 MiB |
| Bun     | WASM   | 64          | 640      | 438.0 → 693.8   | 132.4 ms → 78.8 ms | 248.2 ms → 180.3 ms | 212.6 MiB → 194.2 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 6122.3 ms → 5865.5 ms | 6122.3 ms → 5865.5 ms | 0.16 → 0.17 | – → –       | 1.45 GiB → 1.43 GiB | 14.4 MiB → 15.6 MiB |
| Node.js | WASM   | 8354.9 ms → 8215.9 ms | 8354.9 ms → 8215.9 ms | 0.12 → 0.12 | – → –       | 1.38 GiB → 1.40 GiB | 14.4 MiB → 15.6 MiB |
| Bun     | Native | 6081.3 ms → 5842.1 ms | 6081.3 ms → 5842.1 ms | 0.16 → 0.17 | – → –       | 1.39 GiB → 1.39 GiB | 14.4 MiB → 15.6 MiB |
| Bun     | WASM   | 8063.1 ms → 7676.3 ms | 8063.1 ms → 7676.3 ms | 0.12 → 0.13 | – → –       | 1.38 GiB → 1.30 GiB | 14.4 MiB → 15.6 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 816.0 ms → 719.7 ms | 830.1 ms → 720.0 ms | 1.29 → 1.40 | 1117.7 ms → 1024.3 ms | 452.2 MiB → 333.1 MiB | 1.7 MiB → 1.7 MiB |
| Node.js | WASM   | 962.9 ms → 831.1 ms | 970.6 ms → 852.9 ms | 1.05 → 1.22 | 2051.5 ms → 1723.6 ms | 372.0 MiB → 306.7 MiB | 1.7 MiB → 1.7 MiB |
| Bun     | Native | 809.3 ms → 706.0 ms | 812.1 ms → 709.5 ms | 1.24 → 1.42 | 983.4 ms → 875.5 ms   | 427.9 MiB → 300.3 MiB | 1.7 MiB → 1.7 MiB |
| Bun     | WASM   | 925.1 ms → 785.7 ms | 941.5 ms → 786.4 ms | 1.07 → 1.27 | 1401.3 ms → 1246.5 ms | 320.6 MiB → 302.4 MiB | 1.7 MiB → 1.7 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99        | PDFs/s         | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ------------------ | -------------- | --------------------- |
| Node.js | Native | 8           | 4.01 ms → 3.27 ms | 7.54 ms → 6.02 ms | 15.5 ms → 10.00 ms | 970.6 → 1572.8 | 214.5 MiB → 210.7 MiB |
| Node.js | WASM   | 8           | 22.2 ms → 13.6 ms | 35.0 ms → 24.0 ms | 41.6 ms → 26.8 ms  | 354.4 → 560.7  | 167.3 MiB → 186.7 MiB |
| Bun     | Native | 8           | 5.77 ms → 4.34 ms | 7.51 ms → 6.09 ms | 15.0 ms → 9.72 ms  | 967.1 → 1486.1 | 105.3 MiB → 106.7 MiB |
| Bun     | WASM   | 8           | 22.6 ms → 13.4 ms | 37.9 ms → 18.3 ms | 38.6 ms → 24.9 ms  | 391.0 → 611.5  | 187.5 MiB → 175.6 MiB |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                               | RAM       | Runtimes                   | v1.1.0 (UTC) | v1.2.0 (UTC) |
| -------------- | ---------------------- | ------------ | ----------------------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)                      | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)                      | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S11            | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S12            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 48047070365 --pattern 'benchmark-results-*' --dir benchmark-pairs
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-pairs/* --readme README.md
```
