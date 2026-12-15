# RentnerPDF v1.3.0 vs v1.2.1 benchmarks

Each measurement reads **v1.2.1 → v1.3.0**. The baseline comes from the previous release’s published measurements. The candidate ran the corresponding workloads in a separate GitHub Actions run. Each release retains its own runner and benchmark harness. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.1 (`21b348e`)](https://github.com/RentnerKev/RentnerPDF/commit/21b348e11bfa350432bbbba5a1f8a4d5a16dac11) · [v1.3.0 (`dd81b31`)](https://github.com/RentnerKev/RentnerPDF/commit/dd81b31e6b5d1fd59933cb9bb51144b0993b32d9) · [Published baseline run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48531847623) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/49483285105) · [Raw results](benchmark-results.json)

The README performance table retains the published results for pdfmake 0.3.15 and React-PDF 4.9.2 on Node.js 24.22.3. [Performance table](../README.md#performance) · [Reference measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.34 ms → 0.32 ms | 0.61 ms → 0.57 ms | 6743.6 → 12910.8  | 178.7 ms → 159.8 ms | 123.9 MiB → 122.9 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.31 ms → 0.36 ms | 0.37 ms → 0.43 ms | 6172.7 → 8408.5   | 252.9 ms → 220.7 ms | 150.8 MiB → 141.7 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.14 ms → 0.18 ms | 0.17 ms → 0.23 ms | 12930.7 → 14708.0 | 51.1 ms → 40.7 ms   | 93.7 MiB → 94.9 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.23 ms | 0.23 ms → 0.30 ms | 6744.4 → 9057.1   | 109.4 ms → 81.4 ms  | 147.4 MiB → 128.3 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.08 ms → 1.09 ms | 1.37 ms → 1.44 ms | 1053.7 → 1303.4 | 179.3 ms → 167.7 ms | 141.1 MiB → 140.3 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.32 ms → 1.28 ms | 1.80 ms → 1.72 ms | 933.8 → 931.5   | 274.3 ms → 282.8 ms | 176.9 MiB → 167.8 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.80 ms → 0.79 ms | 0.89 ms → 0.89 ms | 1399.9 → 1413.3 | 54.2 ms → 49.1 ms   | 110.7 MiB → 110.7 MiB | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 0.99 ms → 0.99 ms | 1.50 ms → 1.42 ms | 1101.4 → 1131.6 | 124.7 ms → 97.5 ms  | 152.2 MiB → 139.7 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 36.5 ms → 25.7 ms | 37.5 ms → 26.6 ms | 26.6 → 39.5 | 229.5 ms → 193.1 ms | 176.6 MiB → 176.5 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 79.7 ms → 55.9 ms | 82.5 ms → 58.0 ms | 12.5 → 18.5 | 420.0 ms → 340.0 ms | 219.1 MiB → 219.3 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 41.9 ms → 25.2 ms | 46.4 ms → 26.0 ms | 26.6 → 39.6 | 98.1 ms → 77.0 ms   | 129.2 MiB → 127.7 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 81.6 ms → 56.9 ms | 89.4 ms → 65.6 ms | 12.3 → 17.5 | 264.6 ms → 213.5 ms | 192.1 MiB → 195.2 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 86.7 ms → 98.6 ms   | 113.1 ms → 102.0 ms | 11.3 → 10.5 | 268.6 ms → 357.4 ms | 207.3 MiB → 192.0 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 112.3 ms → 149.3 ms | 126.1 ms → 164.7 ms | 8.77 → 6.85 | 435.7 ms → 633.8 ms | 210.2 MiB → 196.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 79.1 ms → 100.3 ms  | 80.7 ms → 109.3 ms  | 12.6 → 10.4 | 159.4 ms → 190.1 ms | 164.4 MiB → 167.0 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 104.6 ms → 142.2 ms | 110.8 ms → 159.0 ms | 9.63 → 7.20 | 361.7 ms → 514.4 ms | 210.3 MiB → 195.5 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.79 ms → 1.88 ms | 2.17 ms → 2.00 ms | 651.5 → 557.3 | 197.5 ms → 177.8 ms | 189.2 MiB → 190.4 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.46 ms → 2.18 ms | 3.44 ms → 2.91 ms | 503.1 → 482.1 | 311.7 ms → 270.5 ms | 213.3 MiB → 229.2 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.68 ms → 2.27 ms | 1.97 ms → 2.57 ms | 772.6 → 470.4 | 64.0 ms → 52.8 ms   | 163.9 MiB → 165.0 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.45 ms → 2.16 ms | 4.00 ms → 2.95 ms | 477.9 → 511.4 | 159.9 ms → 130.0 ms | 165.3 MiB → 177.5 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.74 ms → 0.80 ms | 0.95 ms → 1.00 ms | 2250.5 → 2603.7 | 209.0 ms → 149.7 ms | 125.3 MiB → 123.7 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.88 ms → 0.82 ms | 1.14 ms → 1.02 ms | 1878.6 → 1796.5 | 261.3 ms → 213.9 ms | 165.1 MiB → 149.2 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.46 ms → 0.49 ms | 0.53 ms → 0.59 ms | 2641.9 → 2551.6 | 51.1 ms → 49.4 ms   | 89.4 MiB → 82.8 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.60 ms → 0.65 ms | 0.89 ms → 0.87 ms | 1981.6 → 1904.4 | 116.6 ms → 84.4 ms  | 147.9 MiB → 140.4 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.70 ms → 0.72 ms | 0.85 ms → 0.90 ms | 2110.6 → 2340.4 | 183.3 ms → 170.1 ms | 136.3 MiB → 132.9 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.87 ms → 0.80 ms | 1.29 ms → 1.02 ms | 1620.6 → 1840.0 | 273.3 ms → 218.8 ms | 171.2 MiB → 157.6 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.45 ms → 0.44 ms | 0.52 ms → 0.53 ms | 2686.8 → 3573.6 | 52.5 ms → 43.4 ms   | 110.3 MiB → 109.8 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.56 ms → 0.58 ms | 0.88 ms → 0.84 ms | 1933.2 → 2143.9 | 123.2 ms → 92.1 ms  | 152.3 MiB → 149.1 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 776.6 → 610.4   | 1.49 ms → 1.95 ms | 116.2 MiB → 114.4 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1336.4 → 949.9  | 1.54 ms → 2.17 ms | 116.3 MiB → 117.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1748.1 → 1299.9 | 1.80 ms → 2.45 ms | 119.0 MiB → 119.0 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2008.2 → 1479.2 | 1.86 ms → 2.54 ms | 120.7 MiB → 117.8 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2082.3 → 1481.0 | 1.86 ms → 2.58 ms | 119.5 MiB → 133.4 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1620.8 → 1217.3 | 1.72 ms → 2.34 ms | 129.6 MiB → 130.0 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 549.0 → 416.1   | 2.77 ms → 3.59 ms | 183.9 MiB → 182.3 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 934.3 → 706.3   | 3.00 ms → 3.96 ms | 242.2 MiB → 234.2 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1098.7 → 809.5  | 3.61 ms → 4.91 ms | 323.2 MiB → 308.3 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1026.5 → 739.7  | 3.88 ms → 5.38 ms | 474.4 MiB → 453.7 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1028.8 → 652.6  | 3.89 ms → 6.07 ms | 789.7 MiB → 746.1 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1552.9 → 1122.1 | 2.56 ms → 3.54 ms | 341.0 MiB → 336.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 759.3 → 567.3   | 1.59 ms → 2.19 ms | 92.9 MiB → 89.3 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1245.9 → 953.2  | 1.74 ms → 2.30 ms | 110.3 MiB → 104.5 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1387.5 → 1248.9 | 1.88 ms → 2.64 ms | 110.6 MiB → 104.5 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1509.6 → 1400.6 | 1.93 ms → 2.69 ms | 110.6 MiB → 104.5 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1551.4 → 1448.2 | 1.97 ms → 2.66 ms | 110.6 MiB → 104.5 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1813.5 → 1266.0 | 1.69 ms → 2.29 ms | 110.6 MiB → 104.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 543.6 → 400.3   | 3.41 ms → 4.39 ms | 195.1 MiB → 184.0 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 719.0 → 509.7   | 5.19 ms → 6.79 ms | 266.4 MiB → 239.9 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 620.9 → 464.2   | 6.41 ms → 8.56 ms | 338.7 MiB → 311.6 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 652.5 → 440.8   | 6.08 ms → 8.98 ms | 473.5 MiB → 428.6 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 461.0 → 356.4   | 8.27 ms → 11.2 ms | 741.4 MiB → 670.4 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1240.8 → 871.4  | 3.20 ms → 4.55 ms | 402.9 MiB → 339.9 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1284.0 → 1012.8 | 0.73 ms → 0.98 ms | 1.14 ms → 1.52 ms   | 113.0 MiB → 112.1 MiB |
| Node.js | Native | 4           | 400      | 2698.4 → 1966.5 | 1.35 ms → 1.86 ms | 3.68 ms → 4.43 ms   | 117.1 MiB → 115.1 MiB |
| Node.js | Native | 16          | 400      | 3220.3 → 2295.8 | 4.59 ms → 6.76 ms | 9.95 ms → 12.4 ms   | 117.0 MiB → 116.3 MiB |
| Node.js | Native | 64          | 640      | 3330.7 → 2431.6 | 16.7 ms → 25.6 ms | 38.1 ms → 42.2 ms   | 134.1 MiB → 132.8 MiB |
| Node.js | WASM   | 1           | 400      | 812.6 → 659.3   | 0.98 ms → 1.28 ms | 2.87 ms → 2.65 ms   | 152.6 MiB → 144.0 MiB |
| Node.js | WASM   | 4           | 400      | 829.2 → 619.3   | 4.01 ms → 5.36 ms | 11.2 ms → 15.6 ms   | 161.1 MiB → 148.2 MiB |
| Node.js | WASM   | 16          | 400      | 839.7 → 619.7   | 15.9 ms → 21.4 ms | 45.1 ms → 61.3 ms   | 155.0 MiB → 151.0 MiB |
| Node.js | WASM   | 64          | 640      | 885.8 → 670.0   | 63.2 ms → 83.4 ms | 133.6 ms → 179.9 ms | 167.8 MiB → 165.3 MiB |
| Bun     | Native | 1           | 400      | 1286.2 → 939.4  | 0.75 ms → 1.00 ms | 1.26 ms → 1.95 ms   | 110.6 MiB → 105.3 MiB |
| Bun     | Native | 4           | 400      | 2325.0 → 1760.1 | 1.43 ms → 1.98 ms | 4.88 ms → 5.36 ms   | 110.6 MiB → 105.3 MiB |
| Bun     | Native | 16          | 400      | 2604.6 → 1948.4 | 5.83 ms → 7.86 ms | 11.8 ms → 14.8 ms   | 110.6 MiB → 105.3 MiB |
| Bun     | Native | 64          | 640      | 3130.8 → 2225.7 | 18.2 ms → 25.0 ms | 33.7 ms → 46.5 ms   | 113.6 MiB → 112.2 MiB |
| Bun     | WASM   | 1           | 400      | 757.7 → 586.7   | 0.97 ms → 1.73 ms | 4.58 ms → 3.92 ms   | 178.2 MiB → 176.1 MiB |
| Bun     | WASM   | 4           | 400      | 804.7 → 519.3   | 3.93 ms → 7.19 ms | 11.8 ms → 16.8 ms   | 188.6 MiB → 174.5 MiB |
| Bun     | WASM   | 16          | 400      | 829.4 → 597.0   | 16.4 ms → 23.5 ms | 35.4 ms → 43.9 ms   | 173.3 MiB → 186.5 MiB |
| Bun     | WASM   | 64          | 640      | 886.9 → 627.7   | 62.5 ms → 82.0 ms | 121.6 ms → 187.1 ms | 201.6 MiB → 190.8 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2665.4 ms → 1868.7 ms | 2718.7 ms → 1922.1 ms | 0.38 → 0.54 | – → –       | 1.47 GiB → 1.54 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 4916.3 ms → 3688.8 ms | 4916.3 ms → 3689.2 ms | 0.20 → 0.27 | – → –       | 1.95 GiB → 1.73 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 2350.0 ms → 2095.8 ms | 2387.0 ms → 2106.6 ms | 0.43 → 0.48 | – → –       | 1.37 GiB → 1.39 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 4934.2 ms → 4077.3 ms | 4934.2 ms → 4077.3 ms | 0.20 → 0.25 | – → –       | 1.47 GiB → 1.48 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 323.7 ms → 291.2 ms | 375.7 ms → 297.1 ms | 3.13 → 3.51 | 664.8 ms → 565.5 ms   | 327.1 MiB → 310.2 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 470.1 ms → 384.2 ms | 477.3 ms → 386.8 ms | 2.12 → 2.60 | 1245.3 ms → 1099.2 ms | 293.2 MiB → 277.2 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 313.9 ms → 270.7 ms | 315.4 ms → 275.7 ms | 3.17 → 3.67 | 507.3 ms → 405.1 ms   | 268.3 MiB → 257.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 453.3 ms → 369.9 ms | 459.4 ms → 376.3 ms | 2.22 → 2.70 | 987.2 ms → 862.7 ms   | 278.6 MiB → 254.1 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.86 ms → 2.79 ms | 4.76 ms → 4.55 ms | 8.26 ms → 8.41 ms | 1896.9 → 1981.4 | 146.3 MiB → 143.7 MiB |
| Node.js | WASM   | 8           | 10.2 ms → 9.66 ms | 19.0 ms → 18.7 ms | 19.5 ms → 19.0 ms | 779.6 → 793.4   | 161.4 MiB → 169.4 MiB |
| Bun     | Native | 8           | 4.21 ms → 4.02 ms | 7.03 ms → 6.23 ms | 9.14 ms → 8.69 ms | 1764.3 → 1870.7 | 97.6 MiB → 95.9 MiB   |
| Bun     | WASM   | 8           | 10.4 ms → 10.4 ms | 18.7 ms → 18.1 ms | 18.4 ms → 18.2 ms | 832.9 → 843.8   | 167.6 MiB → 170.5 MiB |

## Measurement environments

| Release | Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | Date (UTC) |
| ------- | -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ---------- |
| v1.2.1  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |
| v1.2.1  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |
| v1.2.1  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S6, S7         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6973P-C (4 available cores)        | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |
| v1.2.1  | S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S8, S9         | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |
| v1.2.1  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |
| v1.2.1  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S12            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |
| v1.2.1  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15 |

## Reproduce the report

The Benchmark report workflow reads the baseline measurements from the published release tag and measures the candidate. The benchmark-report artifact contains the report, its raw results and the updated README. Run these commands from the repository root to regenerate them. [Benchmark report workflow](../.github/workflows/benchmark-report.yml)

```sh
gh run download 49483285105 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
git show v1.2.1:docs/benchmark-results.json > published-benchmark-results.json
bun run bench:publish benchmark-results/* --published-baseline published-benchmark-results.json --readme README.md
```
