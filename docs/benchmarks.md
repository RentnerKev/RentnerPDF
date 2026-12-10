# RentnerPDF v1.2.0 vs v1.1.0 benchmarks

Each measurement reads **v1.1.0 → v1.2.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.1.0 (`10a3275`)](https://github.com/RentnerKev/RentnerPDF/commit/10a3275032e6b77fc700ed0e0f7b36978439a7c2) · [v1.2.0 (`d4f6821`)](https://github.com/RentnerKev/RentnerPDF/commit/d4f682179b2e5f7839e721d87301ca3a51e75e52) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48092970123) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) combines the v1.2.0 focus results from this report with the RentnerPDF, pdfmake and React-PDF results previously published on December 6. The comparison spans two runner sessions and Node.js versions. [Previous README](https://github.com/RentnerKev/RentnerPDF/blob/b86b34182e6e2ea1fbe2128dea5d8b86a2252125/README.md#performance) · [December 6 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591) · [December 8 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/48092970123)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.33 ms → 0.12 ms | 0.40 ms → 0.16 ms | 2682.8 → 5880.9 | 231.5 ms → 226.5 ms | 157.9 MiB → 159.0 MiB | 6.7 KiB → 6.5 KiB |
| Node.js | WASM   | 0.41 ms → 0.12 ms | 0.77 ms → 0.28 ms | 2376.1 → 7081.5 | 373.1 ms → 322.1 ms | 210.6 MiB → 201.9 MiB | 6.7 KiB → 6.5 KiB |
| Bun     | Native | 0.31 ms → 0.12 ms | 0.38 ms → 0.16 ms | 2633.4 → 6821.8 | 63.6 ms → 61.2 ms   | 93.5 MiB → 92.8 MiB   | 6.7 KiB → 6.5 KiB |
| Bun     | WASM   | 0.38 ms → 0.11 ms | 0.64 ms → 0.21 ms | 2582.3 → 7434.1 | 150.0 ms → 131.2 ms | 189.7 MiB → 214.4 MiB | 6.7 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 2.16 ms → 1.04 ms | 2.93 ms → 1.22 ms | 379.7 → 929.3 | 254.7 ms → 232.2 ms | 154.4 MiB → 152.5 MiB | 24.8 KiB → 24.4 KiB |
| Node.js | WASM   | 2.72 ms → 1.36 ms | 4.52 ms → 2.45 ms | 365.0 → 726.7 | 405.7 ms → 371.9 ms | 209.7 MiB → 195.4 MiB | 24.8 KiB → 24.4 KiB |
| Bun     | Native | 2.01 ms → 1.01 ms | 2.36 ms → 1.41 ms | 495.7 → 976.4 | 67.7 ms → 66.7 ms   | 116.9 MiB → 112.5 MiB | 24.9 KiB → 24.5 KiB |
| Bun     | WASM   | 2.53 ms → 1.32 ms | 5.19 ms → 2.71 ms | 392.6 → 755.7 | 173.4 ms → 158.8 ms | 210.8 MiB → 194.4 MiB | 24.9 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 106.2 ms → 49.0 ms  | 107.1 ms → 51.5 ms  | 9.50 → 20.6 | 343.0 ms → 289.9 ms | 203.9 MiB → 184.3 MiB | 311.1 KiB → 285.9 KiB |
| Node.js | WASM   | 184.8 ms → 109.1 ms | 187.8 ms → 111.0 ms | 5.51 → 9.32 | 664.6 ms → 525.4 ms | 238.8 MiB → 234.7 MiB | 311.1 KiB → 285.9 KiB |
| Bun     | Native | 105.5 ms → 47.8 ms  | 107.4 ms → 49.9 ms  | 9.42 → 20.6 | 178.8 ms → 124.3 ms | 124.0 MiB → 129.8 MiB | 311.1 KiB → 285.9 KiB |
| Bun     | WASM   | 165.0 ms → 106.0 ms | 183.7 ms → 112.3 ms | 6.17 → 9.56 | 426.4 ms → 344.6 ms | 221.8 MiB → 195.6 MiB | 311.1 KiB → 285.9 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 212.4 ms → 114.6 ms | 242.5 ms → 119.1 ms | 4.66 → 8.74 | 414.3 ms → 301.4 ms | 271.4 MiB → 225.0 MiB | 708.6 KiB → 660.8 KiB |
| Node.js | WASM   | 256.0 ms → 159.7 ms | 264.3 ms → 162.2 ms | 3.65 → 6.21 | 664.6 ms → 486.0 ms | 263.7 MiB → 237.6 MiB | 708.6 KiB → 660.8 KiB |
| Bun     | Native | 226.2 ms → 113.4 ms | 247.5 ms → 115.8 ms | 4.42 → 8.65 | 300.2 ms → 209.9 ms | 235.1 MiB → 180.0 MiB | 708.6 KiB → 660.8 KiB |
| Bun     | WASM   | 238.3 ms → 154.1 ms | 243.2 ms → 157.3 ms | 4.19 → 6.54 | 491.0 ms → 421.7 ms | 226.6 MiB → 228.1 MiB | 708.6 KiB → 660.8 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 2.26 ms → 1.64 ms | 2.86 ms → 2.31 ms | 438.5 → 564.2 | 247.6 ms → 268.5 ms | 209.7 MiB → 203.6 MiB | 961.4 KiB → 965.7 KiB |
| Node.js | WASM   | 3.11 ms → 2.37 ms | 5.94 ms → 3.80 ms | 319.5 → 418.1 | 449.7 ms → 398.7 ms | 281.3 MiB → 248.7 MiB | 961.4 KiB → 965.7 KiB |
| Bun     | Native | 2.19 ms → 1.59 ms | 2.97 ms → 2.38 ms | 431.2 → 585.8 | 82.7 ms → 77.2 ms   | 154.1 MiB → 153.0 MiB | 961.4 KiB → 965.7 KiB |
| Bun     | WASM   | 3.36 ms → 2.47 ms | 6.70 ms → 5.24 ms | 289.8 → 395.4 | 226.1 ms → 201.1 ms | 247.2 MiB → 236.6 MiB | 961.4 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.42 ms → 0.43 ms | 1.50 ms → 0.54 ms | 722.5 → 1958.4 | 225.2 ms → 226.1 ms | 165.5 MiB → 175.7 MiB | 25.1 KiB → 24.8 KiB |
| Node.js | WASM   | 1.88 ms → 0.67 ms | 2.99 ms → 1.18 ms | 529.2 → 1431.7 | 382.3 ms → 360.7 ms | 211.8 MiB → 205.4 MiB | 25.1 KiB → 24.8 KiB |
| Bun     | Native | 1.37 ms → 0.45 ms | 1.72 ms → 0.53 ms | 715.4 → 2195.9 | 63.9 ms → 63.6 ms   | 92.9 MiB → 100.1 MiB  | 25.1 KiB → 24.8 KiB |
| Bun     | WASM   | 1.75 ms → 0.62 ms | 2.68 ms → 1.05 ms | 566.2 → 1571.6 | 156.1 ms → 144.1 ms | 189.9 MiB → 185.0 MiB | 25.1 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.87 ms → 0.46 ms | 1.02 ms → 0.60 ms | 1202.9 → 2069.6 | 224.9 ms → 226.7 ms | 151.7 MiB → 148.9 MiB | 9.8 KiB → 9.6 KiB |
| Node.js | WASM   | 1.12 ms → 0.62 ms | 2.10 ms → 1.24 ms | 871.4 → 1524.5  | 380.8 ms → 360.2 ms | 220.3 MiB → 197.6 MiB | 9.8 KiB → 9.6 KiB |
| Bun     | Native | 0.84 ms → 0.44 ms | 0.94 ms → 0.63 ms | 1148.7 → 2234.8 | 64.5 ms → 64.6 ms   | 113.1 MiB → 105.4 MiB | 9.8 KiB → 9.6 KiB |
| Bun     | WASM   | 1.06 ms → 0.58 ms | 1.90 ms → 1.20 ms | 758.5 → 1612.6  | 192.4 ms → 152.6 ms | 210.3 MiB → 218.6 MiB | 9.8 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 436.0 → 546.0   | 2.95 ms → 2.17 ms | 117.2 MiB → 115.8 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 751.6 → 835.9   | 2.85 ms → 2.45 ms | 130.2 MiB → 117.6 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 822.5 → 1211.5  | 3.41 ms → 2.62 ms | 144.6 MiB → 120.6 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1083.0 → 1384.7 | 3.52 ms → 2.68 ms | 148.4 MiB → 119.9 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1064.8 → 1432.6 | 3.66 ms → 2.71 ms | 171.2 MiB → 118.6 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 929.7 → 1339.8  | 3.25 ms → 2.43 ms | 208.3 MiB → 130.8 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 315.0 → 394.0   | 4.78 ms → 3.82 ms | 208.7 MiB → 180.2 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 536.8 → 664.3   | 5.17 ms → 4.15 ms | 263.9 MiB → 231.0 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 517.2 → 684.6   | 6.75 ms → 5.82 ms | 338.1 MiB → 295.1 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 557.2 → 654.3   | 7.13 ms → 6.07 ms | 532.6 MiB → 460.8 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 506.9 → 485.0   | 7.87 ms → 8.22 ms | 912.3 MiB → 822.2 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 821.2 → 991.4   | 4.83 ms → 3.86 ms | 367.1 MiB → 335.5 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 443.7 → 553.6   | 3.02 ms → 2.28 ms | 91.6 MiB → 92.6 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 731.0 → 896.7   | 3.05 ms → 2.53 ms | 113.3 MiB → 101.1 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 934.6 → 1198.2  | 3.64 ms → 2.83 ms | 113.3 MiB → 107.2 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 945.9 → 1312.7  | 3.71 ms → 2.92 ms | 113.3 MiB → 106.9 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1049.8 → 1333.8 | 3.59 ms → 2.89 ms | 113.3 MiB → 105.6 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 988.9 → 1376.1  | 3.19 ms → 2.40 ms | 113.3 MiB → 106.1 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 335.2 → 381.8   | 5.42 ms → 5.03 ms | 225.6 MiB → 191.7 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 412.8 → 446.0   | 8.49 ms → 8.20 ms | 282.8 MiB → 260.5 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 335.4 → 345.6   | 11.8 ms → 11.5 ms | 385.7 MiB → 349.6 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 320.2 → 372.6   | 12.4 ms → 10.7 ms | 485.6 MiB → 449.0 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 246.7 → 280.8   | 16.0 ms → 14.2 ms | 862.5 MiB → 754.5 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 654.7 → 769.5   | 6.06 ms → 5.15 ms | 405.8 MiB → 393.2 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50        | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ------------------ | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 458.1 → 858.2   | 2.14 ms → 1.10 ms  | 2.98 ms → 2.17 ms   | 113.7 MiB → 113.0 MiB |
| Node.js | Native | 4           | 400      | 1000.2 → 1730.6 | 3.91 ms → 2.11 ms  | 7.05 ms → 4.65 ms   | 125.9 MiB → 116.7 MiB |
| Node.js | Native | 16          | 400      | 1116.8 → 1974.4 | 13.7 ms → 7.77 ms  | 20.4 ms → 13.4 ms   | 136.2 MiB → 117.6 MiB |
| Node.js | Native | 64          | 640      | 1077.4 → 2036.1 | 55.5 ms → 31.5 ms  | 92.5 ms → 52.1 ms   | 175.1 MiB → 133.5 MiB |
| Node.js | WASM   | 1           | 400      | 325.8 → 558.5   | 2.79 ms → 1.44 ms  | 4.81 ms → 5.05 ms   | 170.2 MiB → 163.6 MiB |
| Node.js | WASM   | 4           | 400      | 312.7 → 551.5   | 11.4 ms → 5.96 ms  | 32.9 ms → 31.1 ms   | 172.8 MiB → 158.6 MiB |
| Node.js | WASM   | 16          | 400      | 320.9 → 552.5   | 44.9 ms → 23.9 ms  | 86.7 ms → 79.0 ms   | 172.5 MiB → 165.6 MiB |
| Node.js | WASM   | 64          | 640      | 333.4 → 596.5   | 181.9 ms → 92.8 ms | 237.0 ms → 189.9 ms | 188.7 MiB → 176.1 MiB |
| Bun     | Native | 1           | 400      | 469.8 → 844.0   | 2.03 ms → 1.07 ms  | 3.24 ms → 2.63 ms   | 113.3 MiB → 106.5 MiB |
| Bun     | Native | 4           | 400      | 897.2 → 1504.8  | 3.99 ms → 2.29 ms  | 9.68 ms → 6.67 ms   | 113.3 MiB → 106.5 MiB |
| Bun     | Native | 16          | 400      | 986.0 → 1352.4  | 15.0 ms → 11.2 ms  | 27.0 ms → 20.5 ms   | 113.3 MiB → 109.6 MiB |
| Bun     | Native | 64          | 640      | 1106.5 → 1774.4 | 53.1 ms → 32.7 ms  | 71.9 ms → 60.0 ms   | 113.3 MiB → 122.4 MiB |
| Bun     | WASM   | 1           | 400      | 320.0 → 518.8   | 2.57 ms → 1.41 ms  | 5.50 ms → 6.66 ms   | 204.7 MiB → 183.1 MiB |
| Bun     | WASM   | 4           | 400      | 322.4 → 517.0   | 10.6 ms → 6.39 ms  | 21.4 ms → 18.4 ms   | 198.1 MiB → 178.4 MiB |
| Bun     | WASM   | 16          | 400      | 320.6 → 516.8   | 42.4 ms → 24.0 ms  | 103.2 ms → 84.4 ms  | 204.4 MiB → 182.8 MiB |
| Bun     | WASM   | 64          | 640      | 342.4 → 566.8   | 164.7 ms → 96.6 ms | 324.2 ms → 195.2 ms | 203.6 MiB → 190.3 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 6375.9 ms → 2502.0 ms | 6375.9 ms → 2502.0 ms | 0.16 → 0.40 | – → –       | 1.47 GiB → 1.41 GiB | 14.4 MiB → 13.1 MiB |
| Node.js | WASM   | 7951.2 ms → 5054.9 ms | 7951.2 ms → 5054.9 ms | 0.13 → 0.20 | – → –       | 1.42 GiB → 1.37 GiB | 14.4 MiB → 13.1 MiB |
| Bun     | Native | 6372.3 ms → 2419.8 ms | 6372.3 ms → 2419.8 ms | 0.16 → 0.41 | – → –       | 1.40 GiB → 1.34 GiB | 14.4 MiB → 13.1 MiB |
| Bun     | WASM   | 7582.7 ms → 4864.6 ms | 7582.7 ms → 4864.6 ms | 0.13 → 0.21 | – → –       | 1.35 GiB → 1.29 GiB | 14.4 MiB → 13.1 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 626.7 ms → 404.2 ms | 630.5 ms → 412.2 ms | 1.61 → 2.47 | 967.3 ms → 700.0 ms   | 427.5 MiB → 337.7 MiB | 1.7 MiB → 1.6 MiB |
| Node.js | WASM   | 894.9 ms → 586.4 ms | 949.6 ms → 618.1 ms | 1.14 → 1.80 | 1760.8 ms → 1264.4 ms | 373.0 MiB → 303.0 MiB | 1.7 MiB → 1.6 MiB |
| Bun     | Native | 611.2 ms → 400.2 ms | 616.0 ms → 404.7 ms | 1.63 → 2.49 | 812.9 ms → 557.6 ms   | 422.7 MiB → 297.8 MiB | 1.7 MiB → 1.6 MiB |
| Bun     | WASM   | 797.3 ms → 532.4 ms | 797.5 ms → 539.5 ms | 1.24 → 1.91 | 1182.8 ms → 901.8 ms  | 320.5 MiB → 300.0 MiB | 1.7 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 3.36 ms → 1.88 ms | 6.39 ms → 3.80 ms | 12.4 ms → 5.97 ms | 1290.4 → 2584.3 | 208.7 MiB → 156.0 MiB |
| Node.js | WASM   | 8           | 17.6 ms → 8.94 ms | 32.5 ms → 18.0 ms | 33.9 ms → 17.8 ms | 441.4 → 851.9   | 181.7 MiB → 176.2 MiB |
| Bun     | Native | 8           | 4.72 ms → 2.91 ms | 6.23 ms → 5.11 ms | 12.0 ms → 6.67 ms | 1258.9 → 2293.3 | 101.3 MiB → 100.1 MiB |
| Bun     | WASM   | 8           | 18.7 ms → 9.26 ms | 27.4 ms → 15.7 ms | 32.2 ms → 16.7 ms | 471.9 → 924.0   | 197.5 MiB → 192.8 MiB |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.1.0 (UTC) | v1.2.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S8, S9         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S11            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |
| S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-08   | 2026-12-08   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 48092970123 --pattern 'benchmark-results-*' --dir benchmark-pairs
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-pairs/* --readme README.md
```
