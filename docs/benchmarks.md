# RentnerPDF v1.2.1 vs v1.2.0 benchmarks

Each measurement reads **v1.2.0 → v1.2.1**. The baseline comes from the previous release’s published measurements. The candidate ran the corresponding workloads in a separate GitHub Actions run. Each release retains its own runner and benchmark harness. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.0 (`d4f6821`)](https://github.com/RentnerKev/RentnerPDF/commit/d4f682179b2e5f7839e721d87301ca3a51e75e52) · [v1.2.1 (`18c7958`)](https://github.com/RentnerKev/RentnerPDF/commit/18c7958a79631b514250d05304fe58e36f5ae648) · [Published baseline run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48092970123) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48500959524) · [Raw results](benchmark-results.json)

The README performance table retains the published results for pdfmake 0.3.15 and React-PDF 4.9.2 on Node.js 24.22.3. [Performance table](../README.md#performance) · [Reference measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.12 ms → 0.37 ms | 0.16 ms → 0.56 ms | 5880.9 → 15331.0 | 226.5 ms → 148.4 ms | 159.0 MiB → 124.1 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.12 ms → 0.32 ms | 0.28 ms → 0.43 ms | 7081.5 → 10222.7 | 322.1 ms → 210.4 ms | 201.9 MiB → 152.0 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.12 ms → 0.10 ms | 0.16 ms → 0.15 ms | 6821.8 → 19321.9 | 61.2 ms → 40.5 ms   | 92.8 MiB → 93.5 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.11 ms → 0.15 ms | 0.21 ms → 0.20 ms | 7434.1 → 15026.7 | 131.2 ms → 88.7 ms  | 214.4 MiB → 151.7 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.04 ms → 0.95 ms | 1.22 ms → 1.29 ms | 929.3 → 1362.9 | 232.2 ms → 147.4 ms | 152.5 MiB → 141.8 MiB | 24.4 KiB → 24.4 KiB |
| Node.js | WASM   | 1.36 ms → 1.18 ms | 2.45 ms → 1.61 ms | 726.7 → 1045.5 | 371.9 ms → 227.1 ms | 195.4 MiB → 186.9 MiB | 24.4 KiB → 24.4 KiB |
| Bun     | Native | 1.01 ms → 0.69 ms | 1.41 ms → 0.81 ms | 976.4 → 1779.1 | 66.7 ms → 44.6 ms   | 112.5 MiB → 111.5 MiB | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 1.32 ms → 0.89 ms | 2.71 ms → 1.28 ms | 755.7 → 1261.1 | 158.8 ms → 99.0 ms  | 194.4 MiB → 147.4 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median        | Warm p95           | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------ | ------------------ | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 49.0 ms → 32.6 ms  | 51.5 ms → 35.1 ms  | 20.6 → 29.7 | 289.9 ms → 185.1 ms | 184.3 MiB → 182.0 MiB | 285.9 KiB → 285.9 KiB |
| Node.js | WASM   | 109.1 ms → 63.2 ms | 111.0 ms → 66.0 ms | 9.32 → 16.0 | 525.4 ms → 328.3 ms | 234.7 MiB → 213.4 MiB | 285.9 KiB → 285.9 KiB |
| Bun     | Native | 47.8 ms → 30.7 ms  | 49.9 ms → 34.4 ms  | 20.6 → 30.6 | 124.3 ms → 84.1 ms  | 129.8 MiB → 125.9 MiB | 285.9 KiB → 285.9 KiB |
| Bun     | WASM   | 106.0 ms → 63.3 ms | 112.3 ms → 70.0 ms | 9.56 → 15.8 | 344.6 ms → 212.9 ms | 195.6 MiB → 187.4 MiB | 285.9 KiB → 285.9 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 114.6 ms → 176.0 ms | 119.1 ms → 178.5 ms | 8.74 → 5.76 | 301.4 ms → 475.2 ms | 225.0 MiB → 224.8 MiB | 660.8 KiB → 660.8 KiB |
| Node.js | WASM   | 159.7 ms → 278.8 ms | 162.2 ms → 304.1 ms | 6.21 → 3.61 | 486.0 ms → 804.3 ms | 237.6 MiB → 221.1 MiB | 660.8 KiB → 660.8 KiB |
| Bun     | Native | 113.4 ms → 170.4 ms | 115.8 ms → 171.4 ms | 8.65 → 5.82 | 209.9 ms → 307.5 ms | 180.0 MiB → 175.8 MiB | 660.8 KiB → 660.8 KiB |
| Bun     | WASM   | 154.1 ms → 266.8 ms | 157.3 ms → 302.6 ms | 6.54 → 3.64 | 421.7 ms → 690.7 ms | 228.1 MiB → 207.2 MiB | 660.8 KiB → 660.8 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.64 ms → 1.29 ms | 2.31 ms → 1.60 ms | 564.2 → 816.2 | 268.5 ms → 157.4 ms | 203.6 MiB → 192.5 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.37 ms → 1.83 ms | 3.80 ms → 2.44 ms | 418.1 → 631.6 | 398.7 ms → 240.1 ms | 248.7 MiB → 237.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.59 ms → 1.31 ms | 2.38 ms → 1.55 ms | 585.8 → 963.7 | 77.2 ms → 51.0 ms   | 153.0 MiB → 158.5 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.47 ms → 1.70 ms | 5.24 ms → 2.69 ms | 395.4 → 745.0 | 201.1 ms → 125.6 ms | 236.6 MiB → 168.3 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.43 ms → 0.83 ms | 0.54 ms → 0.99 ms | 1958.4 → 2423.4 | 226.1 ms → 183.5 ms | 175.7 MiB → 124.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.67 ms → 1.04 ms | 1.18 ms → 1.40 ms | 1431.7 → 1747.7 | 360.7 ms → 268.0 ms | 205.4 MiB → 158.6 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.45 ms → 0.47 ms | 0.53 ms → 0.59 ms | 2195.9 → 2378.3 | 63.6 ms → 52.8 ms   | 100.1 MiB → 94.3 MiB  | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.62 ms → 0.64 ms | 1.05 ms → 0.99 ms | 1571.6 → 1777.7 | 144.1 ms → 142.3 ms | 185.0 MiB → 149.0 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.46 ms → 0.76 ms | 0.60 ms → 0.95 ms | 2069.6 → 1931.6 | 226.7 ms → 183.6 ms | 148.9 MiB → 135.1 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.62 ms → 0.98 ms | 1.24 ms → 1.37 ms | 1524.5 → 1561.1 | 360.2 ms → 282.0 ms | 197.6 MiB → 156.3 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.44 ms → 0.48 ms | 0.63 ms → 0.57 ms | 2234.8 → 2569.7 | 64.6 ms → 52.2 ms   | 105.4 MiB → 111.0 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.58 ms → 0.61 ms | 1.20 ms → 0.98 ms | 1612.6 → 1918.6 | 152.6 ms → 124.4 ms | 218.6 MiB → 144.0 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 546.0 → 555.0   | 2.17 ms → 2.11 ms | 115.8 MiB → 114.7 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 835.9 → 893.4   | 2.45 ms → 2.33 ms | 117.6 MiB → 118.2 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1211.5 → 988.0  | 2.62 ms → 2.70 ms | 120.6 MiB → 121.5 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1384.7 → 1080.6 | 2.68 ms → 2.74 ms | 119.9 MiB → 120.6 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1432.6 → 1075.8 | 2.71 ms → 2.74 ms | 118.6 MiB → 120.2 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1339.8 → 1253.3 | 2.43 ms → 2.48 ms | 130.8 MiB → 131.7 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 394.0 → 392.6   | 3.82 ms → 3.74 ms | 180.2 MiB → 185.4 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 664.3 → 657.8   | 4.15 ms → 4.23 ms | 231.0 MiB → 245.5 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 684.6 → 741.5   | 5.82 ms → 5.35 ms | 295.1 MiB → 314.0 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 654.3 → 705.0   | 6.07 ms → 5.66 ms | 460.8 MiB → 491.7 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 485.0 → 660.6   | 8.22 ms → 6.03 ms | 822.2 MiB → 831.6 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 991.4 → 1030.0  | 3.86 ms → 3.86 ms | 335.5 MiB → 353.6 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 553.6 → 563.9   | 2.28 ms → 2.21 ms | 92.6 MiB → 90.1 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 896.7 → 817.5   | 2.53 ms → 2.55 ms | 101.1 MiB → 104.5 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1198.2 → 984.1  | 2.83 ms → 2.77 ms | 107.2 MiB → 104.5 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1312.7 → 1091.6 | 2.92 ms → 2.78 ms | 106.9 MiB → 104.5 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1333.8 → 1087.6 | 2.89 ms → 2.90 ms | 105.6 MiB → 104.5 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1376.1 → 1278.3 | 2.40 ms → 2.45 ms | 106.1 MiB → 104.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 381.8 → 388.4   | 5.03 ms → 4.72 ms | 191.7 MiB → 190.8 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 446.0 → 479.9   | 8.20 ms → 7.41 ms | 260.5 MiB → 267.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 345.6 → 402.5   | 11.5 ms → 9.85 ms | 349.6 MiB → 323.6 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 372.6 → 370.6   | 10.7 ms → 10.7 ms | 449.0 MiB → 452.2 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 280.8 → 345.6   | 14.2 ms → 11.5 ms | 754.5 MiB → 759.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 769.5 → 806.3   | 5.15 ms → 4.92 ms | 393.2 MiB → 382.0 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 858.2 → 878.2   | 1.10 ms → 1.11 ms | 2.17 ms → 1.77 ms   | 113.0 MiB → 112.8 MiB |
| Node.js | Native | 4           | 400      | 1730.6 → 1750.6 | 2.11 ms → 2.11 ms | 4.65 ms → 4.12 ms   | 116.7 MiB → 116.3 MiB |
| Node.js | Native | 16          | 400      | 1974.4 → 2010.3 | 7.77 ms → 7.65 ms | 13.4 ms → 14.1 ms   | 117.6 MiB → 116.1 MiB |
| Node.js | Native | 64          | 640      | 2036.1 → 1667.9 | 31.5 ms → 36.1 ms | 52.1 ms → 61.4 ms   | 133.5 MiB → 137.0 MiB |
| Node.js | WASM   | 1           | 400      | 558.5 → 551.5   | 1.44 ms → 1.48 ms | 5.05 ms → 4.82 ms   | 163.6 MiB → 155.2 MiB |
| Node.js | WASM   | 4           | 400      | 551.5 → 585.3   | 5.96 ms → 6.12 ms | 31.1 ms → 11.7 ms   | 158.6 MiB → 166.5 MiB |
| Node.js | WASM   | 16          | 400      | 552.5 → 552.7   | 23.9 ms → 24.1 ms | 79.0 ms → 93.5 ms   | 165.6 MiB → 151.4 MiB |
| Node.js | WASM   | 64          | 640      | 596.5 → 579.9   | 92.8 ms → 97.5 ms | 189.9 ms → 186.8 ms | 176.1 MiB → 164.0 MiB |
| Bun     | Native | 1           | 400      | 844.0 → 870.8   | 1.07 ms → 1.07 ms | 2.63 ms → 1.90 ms   | 106.5 MiB → 107.2 MiB |
| Bun     | Native | 4           | 400      | 1504.8 → 1614.8 | 2.29 ms → 2.22 ms | 6.67 ms → 5.71 ms   | 106.5 MiB → 107.2 MiB |
| Bun     | Native | 16          | 400      | 1352.4 → 1744.4 | 11.2 ms → 8.65 ms | 20.5 ms → 16.7 ms   | 109.6 MiB → 107.3 MiB |
| Bun     | Native | 64          | 640      | 1774.4 → 1951.6 | 32.7 ms → 29.8 ms | 60.0 ms → 51.5 ms   | 122.4 MiB → 108.5 MiB |
| Bun     | WASM   | 1           | 400      | 518.8 → 433.6   | 1.41 ms → 2.02 ms | 6.66 ms → 8.00 ms   | 183.1 MiB → 173.0 MiB |
| Bun     | WASM   | 4           | 400      | 517.0 → 526.6   | 6.39 ms → 6.70 ms | 18.4 ms → 15.2 ms   | 178.4 MiB → 173.7 MiB |
| Bun     | WASM   | 16          | 400      | 516.8 → 550.1   | 24.0 ms → 24.5 ms | 84.4 ms → 48.1 ms   | 182.8 MiB → 179.9 MiB |
| Bun     | WASM   | 64          | 640      | 566.8 → 587.3   | 96.6 ms → 92.4 ms | 195.2 ms → 207.1 ms | 190.3 MiB → 186.3 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2502.0 ms → 2488.7 ms | 2502.0 ms → 2586.6 ms | 0.40 → 0.40 | – → –       | 1.41 GiB → 1.45 GiB | 13.1 MiB → 13.1 MiB |
| Node.js | WASM   | 5054.9 ms → 4571.5 ms | 5054.9 ms → 4571.5 ms | 0.20 → 0.22 | – → –       | 1.37 GiB → 1.78 GiB | 13.1 MiB → 13.1 MiB |
| Bun     | Native | 2419.8 ms → 2235.3 ms | 2419.8 ms → 2255.9 ms | 0.41 → 0.45 | – → –       | 1.34 GiB → 1.43 GiB | 13.1 MiB → 13.1 MiB |
| Bun     | WASM   | 4864.6 ms → 4551.4 ms | 4864.6 ms → 4551.4 ms | 0.21 → 0.22 | – → –       | 1.29 GiB → 1.62 GiB | 13.1 MiB → 13.1 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 404.2 ms → 412.2 ms | 412.2 ms → 415.9 ms | 2.47 → 2.33 | 700.0 ms → 710.3 ms   | 337.7 MiB → 355.0 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 586.4 ms → 577.1 ms | 618.1 ms → 585.5 ms | 1.80 → 1.71 | 1264.4 ms → 1274.8 ms | 303.0 MiB → 301.5 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 400.2 ms → 405.4 ms | 404.7 ms → 412.0 ms | 2.49 → 2.21 | 557.6 ms → 582.5 ms   | 297.8 MiB → 317.0 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 532.4 ms → 545.3 ms | 539.5 ms → 553.2 ms | 1.91 → 1.85 | 901.8 ms → 919.1 ms   | 300.0 MiB → 291.6 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.88 ms → 2.04 ms | 3.80 ms → 3.60 ms | 5.97 ms → 6.63 ms | 2584.3 → 2493.6 | 156.0 MiB → 161.4 MiB |
| Node.js | WASM   | 8           | 8.94 ms → 8.59 ms | 18.0 ms → 17.5 ms | 17.8 ms → 17.5 ms | 851.9 → 860.5   | 176.2 MiB → 164.1 MiB |
| Bun     | Native | 8           | 2.91 ms → 2.51 ms | 5.11 ms → 4.43 ms | 6.67 ms → 6.62 ms | 2293.3 → 2502.9 | 100.1 MiB → 98.4 MiB  |
| Bun     | WASM   | 8           | 9.26 ms → 8.85 ms | 15.7 ms → 16.2 ms | 16.7 ms → 16.7 ms | 924.0 → 915.3   | 192.8 MiB → 176.5 MiB |

## Measurement environments

| Release | Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | Date (UTC) |
| ------- | -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ---------- |
| v1.2.0  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S8, S9         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S8, S9         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S11            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.2.0  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08 |
| v1.2.1  | S13            | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |

## Reproduce the report

The Benchmark report workflow reads the baseline measurements from the published release tag and measures the candidate. The benchmark-report artifact contains the report, its raw results and the updated README. Run these commands from the repository root to regenerate them. [Benchmark report workflow](../.github/workflows/benchmark-report.yml)

```sh
gh run download 48500959524 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
git show v1.2.0:docs/benchmark-results.json > published-benchmark-results.json
bun run bench:publish benchmark-results/* --published-baseline published-benchmark-results.json --readme README.md
```
