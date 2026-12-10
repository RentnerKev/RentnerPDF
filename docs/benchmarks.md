# RentnerPDF v1.2.1 vs v1.2.0 benchmarks

Each measurement reads **v1.2.0 → v1.2.1**. The baseline comes from the previous release’s published measurements. The candidate ran the corresponding workloads in a separate GitHub Actions run. Each release retains its own runner and benchmark harness. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.0 (`d4f6821`)](https://github.com/RentnerKev/RentnerPDF/commit/d4f682179b2e5f7839e721d87301ca3a51e75e52) · [v1.2.1 (`21b348e`)](https://github.com/RentnerKev/RentnerPDF/commit/21b348e11bfa350432bbbba5a1f8a4d5a16dac11) · [Published baseline run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48092970123) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48531847623) · [Raw results](benchmark-results.json)

The README performance table retains the published results for pdfmake 0.3.15 and React-PDF 4.9.2 on Node.js 24.22.3. [Performance table](../README.md#performance) · [Reference measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.12 ms → 0.34 ms | 0.16 ms → 0.61 ms | 5880.9 → 6743.6  | 226.5 ms → 178.7 ms | 159.0 MiB → 123.9 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.12 ms → 0.31 ms | 0.28 ms → 0.37 ms | 7081.5 → 6172.7  | 322.1 ms → 252.9 ms | 201.9 MiB → 150.8 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.12 ms → 0.14 ms | 0.16 ms → 0.17 ms | 6821.8 → 12930.7 | 61.2 ms → 51.1 ms   | 92.8 MiB → 93.7 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.11 ms → 0.17 ms | 0.21 ms → 0.23 ms | 7434.1 → 6744.4  | 131.2 ms → 109.4 ms | 214.4 MiB → 147.4 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.04 ms → 1.08 ms | 1.22 ms → 1.37 ms | 929.3 → 1053.7 | 232.2 ms → 179.3 ms | 152.5 MiB → 141.1 MiB | 24.4 KiB → 24.3 KiB |
| Node.js | WASM   | 1.36 ms → 1.32 ms | 2.45 ms → 1.80 ms | 726.7 → 933.8  | 371.9 ms → 274.3 ms | 195.4 MiB → 176.9 MiB | 24.4 KiB → 24.3 KiB |
| Bun     | Native | 1.01 ms → 0.80 ms | 1.41 ms → 0.89 ms | 976.4 → 1399.9 | 66.7 ms → 54.2 ms   | 112.5 MiB → 110.7 MiB | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 1.32 ms → 0.99 ms | 2.71 ms → 1.50 ms | 755.7 → 1101.4 | 158.8 ms → 124.7 ms | 194.4 MiB → 152.2 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median        | Warm p95           | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------ | ------------------ | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 49.0 ms → 36.5 ms  | 51.5 ms → 37.5 ms  | 20.6 → 26.6 | 289.9 ms → 229.5 ms | 184.3 MiB → 176.6 MiB | 285.9 KiB → 282.6 KiB |
| Node.js | WASM   | 109.1 ms → 79.7 ms | 111.0 ms → 82.5 ms | 9.32 → 12.5 | 525.4 ms → 420.0 ms | 234.7 MiB → 219.1 MiB | 285.9 KiB → 282.6 KiB |
| Bun     | Native | 47.8 ms → 41.9 ms  | 49.9 ms → 46.4 ms  | 20.6 → 26.6 | 124.3 ms → 98.1 ms  | 129.8 MiB → 129.2 MiB | 285.9 KiB → 282.6 KiB |
| Bun     | WASM   | 106.0 ms → 81.6 ms | 112.3 ms → 89.4 ms | 9.56 → 12.3 | 344.6 ms → 264.6 ms | 195.6 MiB → 192.1 MiB | 285.9 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 114.6 ms → 86.7 ms  | 119.1 ms → 113.1 ms | 8.74 → 11.3 | 301.4 ms → 268.6 ms | 225.0 MiB → 207.3 MiB | 660.8 KiB → 648.6 KiB |
| Node.js | WASM   | 159.7 ms → 112.3 ms | 162.2 ms → 126.1 ms | 6.21 → 8.77 | 486.0 ms → 435.7 ms | 237.6 MiB → 210.2 MiB | 660.8 KiB → 648.6 KiB |
| Bun     | Native | 113.4 ms → 79.1 ms  | 115.8 ms → 80.7 ms  | 8.65 → 12.6 | 209.9 ms → 159.4 ms | 180.0 MiB → 164.4 MiB | 660.8 KiB → 648.6 KiB |
| Bun     | WASM   | 154.1 ms → 104.6 ms | 157.3 ms → 110.8 ms | 6.54 → 9.63 | 421.7 ms → 361.7 ms | 228.1 MiB → 210.3 MiB | 660.8 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.64 ms → 1.79 ms | 2.31 ms → 2.17 ms | 564.2 → 651.5 | 268.5 ms → 197.5 ms | 203.6 MiB → 189.2 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.37 ms → 2.46 ms | 3.80 ms → 3.44 ms | 418.1 → 503.1 | 398.7 ms → 311.7 ms | 248.7 MiB → 213.3 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.59 ms → 1.68 ms | 2.38 ms → 1.97 ms | 585.8 → 772.6 | 77.2 ms → 64.0 ms   | 153.0 MiB → 163.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.47 ms → 2.45 ms | 5.24 ms → 4.00 ms | 395.4 → 477.9 | 201.1 ms → 159.9 ms | 236.6 MiB → 165.3 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.43 ms → 0.74 ms | 0.54 ms → 0.95 ms | 1958.4 → 2250.5 | 226.1 ms → 209.0 ms | 175.7 MiB → 125.3 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.67 ms → 0.88 ms | 1.18 ms → 1.14 ms | 1431.7 → 1878.6 | 360.7 ms → 261.3 ms | 205.4 MiB → 165.1 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.45 ms → 0.46 ms | 0.53 ms → 0.53 ms | 2195.9 → 2641.9 | 63.6 ms → 51.1 ms   | 100.1 MiB → 89.4 MiB  | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.62 ms → 0.60 ms | 1.05 ms → 0.89 ms | 1571.6 → 1981.6 | 144.1 ms → 116.6 ms | 185.0 MiB → 147.9 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.46 ms → 0.70 ms | 0.60 ms → 0.85 ms | 2069.6 → 2110.6 | 226.7 ms → 183.3 ms | 148.9 MiB → 136.3 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.62 ms → 0.87 ms | 1.24 ms → 1.29 ms | 1524.5 → 1620.6 | 360.2 ms → 273.3 ms | 197.6 MiB → 171.2 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.44 ms → 0.45 ms | 0.63 ms → 0.52 ms | 2234.8 → 2686.8 | 64.6 ms → 52.5 ms   | 105.4 MiB → 110.3 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.58 ms → 0.56 ms | 1.20 ms → 0.88 ms | 1612.6 → 1933.2 | 152.6 ms → 123.2 ms | 218.6 MiB → 152.3 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 546.0 → 776.6   | 2.17 ms → 1.49 ms | 115.8 MiB → 116.2 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 835.9 → 1336.4  | 2.45 ms → 1.54 ms | 117.6 MiB → 116.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1211.5 → 1748.1 | 2.62 ms → 1.80 ms | 120.6 MiB → 119.0 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1384.7 → 2008.2 | 2.68 ms → 1.86 ms | 119.9 MiB → 120.7 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1432.6 → 2082.3 | 2.71 ms → 1.86 ms | 118.6 MiB → 119.5 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1339.8 → 1620.8 | 2.43 ms → 1.72 ms | 130.8 MiB → 129.6 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 394.0 → 549.0   | 3.82 ms → 2.77 ms | 180.2 MiB → 183.9 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 664.3 → 934.3   | 4.15 ms → 3.00 ms | 231.0 MiB → 242.2 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 684.6 → 1098.7  | 5.82 ms → 3.61 ms | 295.1 MiB → 323.2 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 654.3 → 1026.5  | 6.07 ms → 3.88 ms | 460.8 MiB → 474.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 485.0 → 1028.8  | 8.22 ms → 3.89 ms | 822.2 MiB → 789.7 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 991.4 → 1552.9  | 3.86 ms → 2.56 ms | 335.5 MiB → 341.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 553.6 → 759.3   | 2.28 ms → 1.59 ms | 92.6 MiB → 92.9 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 896.7 → 1245.9  | 2.53 ms → 1.74 ms | 101.1 MiB → 110.3 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1198.2 → 1387.5 | 2.83 ms → 1.88 ms | 107.2 MiB → 110.6 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1312.7 → 1509.6 | 2.92 ms → 1.93 ms | 106.9 MiB → 110.6 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1333.8 → 1551.4 | 2.89 ms → 1.97 ms | 105.6 MiB → 110.6 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1376.1 → 1813.5 | 2.40 ms → 1.69 ms | 106.1 MiB → 110.6 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 381.8 → 543.6   | 5.03 ms → 3.41 ms | 191.7 MiB → 195.1 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 446.0 → 719.0   | 8.20 ms → 5.19 ms | 260.5 MiB → 266.4 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 345.6 → 620.9   | 11.5 ms → 6.41 ms | 349.6 MiB → 338.7 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 372.6 → 652.5   | 10.7 ms → 6.08 ms | 449.0 MiB → 473.5 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 280.8 → 461.0   | 14.2 ms → 8.27 ms | 754.5 MiB → 741.4 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 769.5 → 1240.8  | 5.15 ms → 3.20 ms | 393.2 MiB → 402.9 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 858.2 → 1284.0  | 1.10 ms → 0.73 ms | 2.17 ms → 1.14 ms   | 113.0 MiB → 113.0 MiB |
| Node.js | Native | 4           | 400      | 1730.6 → 2698.4 | 2.11 ms → 1.35 ms | 4.65 ms → 3.68 ms   | 116.7 MiB → 117.1 MiB |
| Node.js | Native | 16          | 400      | 1974.4 → 3220.3 | 7.77 ms → 4.59 ms | 13.4 ms → 9.95 ms   | 117.6 MiB → 117.0 MiB |
| Node.js | Native | 64          | 640      | 2036.1 → 3330.7 | 31.5 ms → 16.7 ms | 52.1 ms → 38.1 ms   | 133.5 MiB → 134.1 MiB |
| Node.js | WASM   | 1           | 400      | 558.5 → 812.6   | 1.44 ms → 0.98 ms | 5.05 ms → 2.87 ms   | 163.6 MiB → 152.6 MiB |
| Node.js | WASM   | 4           | 400      | 551.5 → 829.2   | 5.96 ms → 4.01 ms | 31.1 ms → 11.2 ms   | 158.6 MiB → 161.1 MiB |
| Node.js | WASM   | 16          | 400      | 552.5 → 839.7   | 23.9 ms → 15.9 ms | 79.0 ms → 45.1 ms   | 165.6 MiB → 155.0 MiB |
| Node.js | WASM   | 64          | 640      | 596.5 → 885.8   | 92.8 ms → 63.2 ms | 189.9 ms → 133.6 ms | 176.1 MiB → 167.8 MiB |
| Bun     | Native | 1           | 400      | 844.0 → 1286.2  | 1.07 ms → 0.75 ms | 2.63 ms → 1.26 ms   | 106.5 MiB → 110.6 MiB |
| Bun     | Native | 4           | 400      | 1504.8 → 2325.0 | 2.29 ms → 1.43 ms | 6.67 ms → 4.88 ms   | 106.5 MiB → 110.6 MiB |
| Bun     | Native | 16          | 400      | 1352.4 → 2604.6 | 11.2 ms → 5.83 ms | 20.5 ms → 11.8 ms   | 109.6 MiB → 110.6 MiB |
| Bun     | Native | 64          | 640      | 1774.4 → 3130.8 | 32.7 ms → 18.2 ms | 60.0 ms → 33.7 ms   | 122.4 MiB → 113.6 MiB |
| Bun     | WASM   | 1           | 400      | 518.8 → 757.7   | 1.41 ms → 0.97 ms | 6.66 ms → 4.58 ms   | 183.1 MiB → 178.2 MiB |
| Bun     | WASM   | 4           | 400      | 517.0 → 804.7   | 6.39 ms → 3.93 ms | 18.4 ms → 11.8 ms   | 178.4 MiB → 188.6 MiB |
| Bun     | WASM   | 16          | 400      | 516.8 → 829.4   | 24.0 ms → 16.4 ms | 84.4 ms → 35.4 ms   | 182.8 MiB → 173.3 MiB |
| Bun     | WASM   | 64          | 640      | 566.8 → 886.9   | 96.6 ms → 62.5 ms | 195.2 ms → 121.6 ms | 190.3 MiB → 201.6 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2502.0 ms → 2665.4 ms | 2502.0 ms → 2718.7 ms | 0.40 → 0.38 | – → –       | 1.41 GiB → 1.47 GiB | 13.1 MiB → 13.0 MiB |
| Node.js | WASM   | 5054.9 ms → 4916.3 ms | 5054.9 ms → 4916.3 ms | 0.20 → 0.20 | – → –       | 1.37 GiB → 1.95 GiB | 13.1 MiB → 13.0 MiB |
| Bun     | Native | 2419.8 ms → 2350.0 ms | 2419.8 ms → 2387.0 ms | 0.41 → 0.43 | – → –       | 1.34 GiB → 1.37 GiB | 13.1 MiB → 13.0 MiB |
| Bun     | WASM   | 4864.6 ms → 4934.2 ms | 4864.6 ms → 4934.2 ms | 0.21 → 0.20 | – → –       | 1.29 GiB → 1.47 GiB | 13.1 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 404.2 ms → 323.7 ms | 412.2 ms → 375.7 ms | 2.47 → 3.13 | 700.0 ms → 664.8 ms   | 337.7 MiB → 327.1 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 586.4 ms → 470.1 ms | 618.1 ms → 477.3 ms | 1.80 → 2.12 | 1264.4 ms → 1245.3 ms | 303.0 MiB → 293.2 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 400.2 ms → 313.9 ms | 404.7 ms → 315.4 ms | 2.49 → 3.17 | 557.6 ms → 507.3 ms   | 297.8 MiB → 268.3 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 532.4 ms → 453.3 ms | 539.5 ms → 459.4 ms | 1.91 → 2.22 | 901.8 ms → 987.2 ms   | 300.0 MiB → 278.6 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.88 ms → 2.86 ms | 3.80 ms → 4.76 ms | 5.97 ms → 8.26 ms | 2584.3 → 1896.9 | 156.0 MiB → 146.3 MiB |
| Node.js | WASM   | 8           | 8.94 ms → 10.2 ms | 18.0 ms → 19.0 ms | 17.8 ms → 19.5 ms | 851.9 → 779.6   | 176.2 MiB → 161.4 MiB |
| Bun     | Native | 8           | 2.91 ms → 4.21 ms | 5.11 ms → 7.03 ms | 6.67 ms → 9.14 ms | 2293.3 → 1764.3 | 100.1 MiB → 97.6 MiB  |
| Bun     | WASM   | 8           | 9.26 ms → 10.4 ms | 15.7 ms → 18.7 ms | 16.7 ms → 18.4 ms | 924.0 → 832.9   | 192.8 MiB → 167.6 MiB |

### S13 projection

The release measurements above used separate runners. The published v1.2.0 result was 2,584.3 PDFs/s with 1.88 ms p99 timer drift on an AMD EPYC 9V74. The v1.2.1 run measured 1,896.9 PDFs/s with 2.86 ms p99 timer drift on an AMD EPYC 7763. The +51.6% change in timer drift compares those two runs.

On each of two four-vCPU AMD EPYC 9V45 runners, both versions used the native engine on Node.js 24.23.0 in six alternating measurement pairs. The median throughput gains were 19.1% and 17.4%. Median p99 timer drift fell from 1.33 to 1.11 ms and from 1.26 to 1.07 ms. [Paired S13 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/48536844471)

The README uses 3,050 PDFs/s within the 3,033 to 3,078 PDFs/s range obtained by applying the two runners’ median throughput gains to the published v1.2.0 rate. It estimates p99 timer drift by multiplying the published v1.2.0 p99 by 0.8396, the median of the 12 paired candidate-to-baseline p99 ratios. Both projections assume the relative effects carry over to the original AMD EPYC 9V74 runner.

## Measurement environments

| Release | Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | Date (UTC) |
| ------- | -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ---------- |
| v1.2.0  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S8, S9         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S11            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |

## Reproduce the report

The Benchmark report workflow reads the baseline measurements from the published release tag and measures the candidate. The benchmark-report artifact contains the report, its raw results and the updated README. Run these commands from the repository root to regenerate them. [Benchmark report workflow](../.github/workflows/benchmark-report.yml)

```sh
gh run download 48531847623 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
git show v1.2.0:docs/benchmark-results.json > published-benchmark-results.json
bun run bench:publish benchmark-results/* --published-baseline published-benchmark-results.json --readme README.md
```
