# RentnerPDF v1.3.0 vs v1.2.1 benchmarks

Each measurement reads **v1.2.1 → v1.3.0**. The baseline comes from the previous release’s published measurements. The candidate ran the corresponding workloads in a separate GitHub Actions run. Each release retains its own runner and benchmark harness. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.1 (`21b348e`)](https://github.com/RentnerKev/RentnerPDF/commit/21b348e11bfa350432bbbba5a1f8a4d5a16dac11) · [v1.3.0 (`0dd26ab`)](https://github.com/RentnerKev/RentnerPDF/commit/0dd26ab2340694a95101b864c2c259da6ae96ea7) · [Published baseline run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48531847623) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/49399265704) · [Raw results](benchmark-results.json)

The README performance table retains the published results for pdfmake 0.3.15 and React-PDF 4.9.2 on Node.js 24.22.3. [Performance table](../README.md#performance) · [Reference measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.34 ms → 0.46 ms | 0.61 ms → 0.55 ms | 6743.6 → 8083.2   | 178.7 ms → 185.4 ms | 123.9 MiB → 122.2 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.31 ms → 0.34 ms | 0.37 ms → 0.47 ms | 6172.7 → 5429.2   | 252.9 ms → 278.8 ms | 150.8 MiB → 143.4 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.14 ms → 0.15 ms | 0.17 ms → 0.19 ms | 12930.7 → 11195.5 | 51.1 ms → 51.8 ms   | 93.7 MiB → 93.9 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.23 ms → 0.24 ms | 6744.4 → 7131.2   | 109.4 ms → 95.3 ms  | 147.4 MiB → 131.9 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.08 ms → 1.14 ms | 1.37 ms → 1.44 ms | 1053.7 → 1173.8 | 179.3 ms → 193.0 ms | 141.1 MiB → 140.5 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.32 ms → 1.40 ms | 1.80 ms → 1.90 ms | 933.8 → 901.0   | 274.3 ms → 280.3 ms | 176.9 MiB → 163.6 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.80 ms → 0.81 ms | 0.89 ms → 0.97 ms | 1399.9 → 1336.3 | 54.2 ms → 56.3 ms   | 110.7 MiB → 109.3 MiB | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 0.99 ms → 1.02 ms | 1.50 ms → 1.70 ms | 1101.4 → 1044.6 | 124.7 ms → 118.3 ms | 152.2 MiB → 138.6 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median        | Warm p95           | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------ | ------------------ | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 36.5 ms → 161.8 ms | 37.5 ms → 164.2 ms | 26.6 → 6.15 | 229.5 ms → 349.2 ms | 176.6 MiB → 181.0 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 79.7 ms → 473.5 ms | 82.5 ms → 475.6 ms | 12.5 → 2.13 | 420.0 ms → 787.1 ms | 219.1 MiB → 202.7 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 41.9 ms → 160.4 ms | 46.4 ms → 166.9 ms | 26.6 → 6.07 | 98.1 ms → 219.3 ms  | 129.2 MiB → 126.4 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 81.6 ms → 463.2 ms | 89.4 ms → 471.6 ms | 12.3 → 2.16 | 264.6 ms → 640.3 ms | 192.1 MiB → 201.9 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 86.7 ms → 178.3 ms  | 113.1 ms → 184.8 ms | 11.3 → 6.50 | 268.6 ms → 379.3 ms | 207.3 MiB → 208.6 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 112.3 ms → 290.4 ms | 126.1 ms → 293.5 ms | 8.77 → 3.49 | 435.7 ms → 720.6 ms | 210.2 MiB → 198.9 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 79.1 ms → 152.8 ms  | 80.7 ms → 157.7 ms  | 12.6 → 6.55 | 159.4 ms → 246.4 ms | 164.4 MiB → 160.3 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 104.6 ms → 279.1 ms | 110.8 ms → 301.0 ms | 9.63 → 3.56 | 361.7 ms → 705.2 ms | 210.3 MiB → 191.7 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.79 ms → 1.73 ms | 2.17 ms → 2.16 ms | 651.5 → 633.7 | 197.5 ms → 199.1 ms | 189.2 MiB → 189.6 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.46 ms → 2.62 ms | 3.44 ms → 3.69 ms | 503.1 → 462.2 | 311.7 ms → 314.4 ms | 213.3 MiB → 225.7 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.68 ms → 2.69 ms | 1.97 ms → 2.97 ms | 772.6 → 417.5 | 64.0 ms → 66.0 ms   | 163.9 MiB → 161.0 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.45 ms → 2.54 ms | 4.00 ms → 3.80 ms | 477.9 → 489.5 | 159.9 ms → 153.5 ms | 165.3 MiB → 182.6 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.74 ms → 0.89 ms | 0.95 ms → 1.28 ms | 2250.5 → 1582.9 | 209.0 ms → 279.0 ms | 125.3 MiB → 121.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.88 ms → 1.09 ms | 1.14 ms → 1.53 ms | 1878.6 → 1296.0 | 261.3 ms → 335.0 ms | 165.1 MiB → 150.0 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.46 ms → 0.57 ms | 0.53 ms → 0.69 ms | 2641.9 → 1920.1 | 51.1 ms → 66.9 ms   | 89.4 MiB → 82.6 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.60 ms → 0.77 ms | 0.89 ms → 1.22 ms | 1981.6 → 1360.6 | 116.6 ms → 135.1 ms | 147.9 MiB → 143.6 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.70 ms → 0.86 ms | 0.85 ms → 1.08 ms | 2110.6 → 1523.3 | 183.3 ms → 241.7 ms | 136.3 MiB → 134.3 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.87 ms → 1.08 ms | 1.29 ms → 1.59 ms | 1620.6 → 1259.1 | 273.3 ms → 343.6 ms | 171.2 MiB → 167.1 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.45 ms → 0.57 ms | 0.52 ms → 0.72 ms | 2686.8 → 1931.6 | 52.5 ms → 66.5 ms   | 110.3 MiB → 106.3 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.56 ms → 0.74 ms | 0.88 ms → 1.22 ms | 1933.2 → 1468.1 | 123.2 ms → 144.1 ms | 152.3 MiB → 145.5 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 776.6 → 738.0   | 1.49 ms → 1.61 ms | 116.2 MiB → 114.8 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1336.4 → 1234.6 | 1.54 ms → 1.68 ms | 116.3 MiB → 116.0 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1748.1 → 1646.6 | 1.80 ms → 1.92 ms | 119.0 MiB → 119.0 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2008.2 → 1554.8 | 1.86 ms → 1.97 ms | 120.7 MiB → 117.7 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2082.3 → 1480.8 | 1.86 ms → 1.98 ms | 119.5 MiB → 118.1 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1620.8 → 1627.9 | 1.72 ms → 1.81 ms | 129.6 MiB → 132.0 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 549.0 → 516.7   | 2.77 ms → 2.77 ms | 183.9 MiB → 183.8 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 934.3 → 862.0   | 3.00 ms → 3.14 ms | 242.2 MiB → 219.4 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1098.7 → 1023.9 | 3.61 ms → 3.87 ms | 323.2 MiB → 310.8 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1026.5 → 924.8  | 3.88 ms → 4.32 ms | 474.4 MiB → 443.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1028.8 → 844.2  | 3.89 ms → 4.73 ms | 789.7 MiB → 744.2 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1552.9 → 1439.2 | 2.56 ms → 2.77 ms | 341.0 MiB → 347.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 759.3 → 690.5   | 1.59 ms → 1.84 ms | 92.9 MiB → 90.2 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1245.9 → 1051.4 | 1.74 ms → 1.94 ms | 110.3 MiB → 106.9 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1387.5 → 1333.7 | 1.88 ms → 2.05 ms | 110.6 MiB → 106.9 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1509.6 → 1541.9 | 1.93 ms → 2.06 ms | 110.6 MiB → 106.9 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1551.4 → 1668.7 | 1.97 ms → 2.09 ms | 110.6 MiB → 106.9 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1813.5 → 1821.3 | 1.69 ms → 1.79 ms | 110.6 MiB → 106.9 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 543.6 → 518.1   | 3.41 ms → 3.29 ms | 195.1 MiB → 195.7 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 719.0 → 685.8   | 5.19 ms → 5.03 ms | 266.4 MiB → 273.9 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 620.9 → 572.1   | 6.41 ms → 6.95 ms | 338.7 MiB → 332.1 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 652.5 → 583.1   | 6.08 ms → 6.81 ms | 473.5 MiB → 425.3 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 461.0 → 476.8   | 8.27 ms → 8.32 ms | 741.4 MiB → 676.1 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1240.8 → 1167.3 | 3.20 ms → 3.40 ms | 402.9 MiB → 368.5 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1284.0 → 1305.8 | 0.73 ms → 0.72 ms | 1.14 ms → 1.15 ms   | 113.0 MiB → 109.5 MiB |
| Node.js | Native | 4           | 400      | 2698.4 → 2638.0 | 1.35 ms → 1.39 ms | 3.68 ms → 3.48 ms   | 117.1 MiB → 114.6 MiB |
| Node.js | Native | 16          | 400      | 3220.3 → 3126.0 | 4.59 ms → 4.72 ms | 9.95 ms → 10.0 ms   | 117.0 MiB → 115.9 MiB |
| Node.js | Native | 64          | 640      | 3330.7 → 3363.9 | 16.7 ms → 18.1 ms | 38.1 ms → 35.2 ms   | 134.1 MiB → 133.3 MiB |
| Node.js | WASM   | 1           | 400      | 812.6 → 819.4   | 0.98 ms → 0.98 ms | 2.87 ms → 2.70 ms   | 152.6 MiB → 147.5 MiB |
| Node.js | WASM   | 4           | 400      | 829.2 → 841.0   | 4.01 ms → 4.04 ms | 11.2 ms → 16.2 ms   | 161.1 MiB → 155.2 MiB |
| Node.js | WASM   | 16          | 400      | 839.7 → 866.9   | 15.9 ms → 16.1 ms | 45.1 ms → 60.0 ms   | 155.0 MiB → 149.7 MiB |
| Node.js | WASM   | 64          | 640      | 885.8 → 914.7   | 63.2 ms → 61.8 ms | 133.6 ms → 121.7 ms | 167.8 MiB → 168.9 MiB |
| Bun     | Native | 1           | 400      | 1286.2 → 1231.8 | 0.75 ms → 0.76 ms | 1.26 ms → 1.39 ms   | 110.6 MiB → 106.9 MiB |
| Bun     | Native | 4           | 400      | 2325.0 → 2373.7 | 1.43 ms → 1.47 ms | 4.88 ms → 4.41 ms   | 110.6 MiB → 106.9 MiB |
| Bun     | Native | 16          | 400      | 2604.6 → 2721.9 | 5.83 ms → 5.45 ms | 11.8 ms → 11.8 ms   | 110.6 MiB → 106.9 MiB |
| Bun     | Native | 64          | 640      | 3130.8 → 3093.4 | 18.2 ms → 18.3 ms | 33.7 ms → 34.1 ms   | 113.6 MiB → 108.0 MiB |
| Bun     | WASM   | 1           | 400      | 757.7 → 762.7   | 0.97 ms → 1.07 ms | 4.58 ms → 4.06 ms   | 178.2 MiB → 189.7 MiB |
| Bun     | WASM   | 4           | 400      | 804.7 → 750.6   | 3.93 ms → 4.49 ms | 11.8 ms → 13.3 ms   | 188.6 MiB → 185.8 MiB |
| Bun     | WASM   | 16          | 400      | 829.4 → 799.4   | 16.4 ms → 17.5 ms | 35.4 ms → 31.8 ms   | 173.3 MiB → 189.0 MiB |
| Bun     | WASM   | 64          | 640      | 886.9 → 854.3   | 62.5 ms → 62.4 ms | 121.6 ms → 134.6 ms | 201.6 MiB → 199.3 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median            | Warm p95               | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | ---------------------- | ---------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2665.4 ms → 9418.4 ms  | 2718.7 ms → 9418.4 ms  | 0.38 → 0.11 | – → –       | 1.47 GiB → 1.34 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 4916.3 ms → 25478.1 ms | 4916.3 ms → 25478.1 ms | 0.20 → 0.04 | – → –       | 1.95 GiB → 1.75 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 2350.0 ms → 9399.0 ms  | 2387.0 ms → 9399.0 ms  | 0.43 → 0.11 | – → –       | 1.37 GiB → 1.36 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 4934.2 ms → 24887.5 ms | 4934.2 ms → 24887.5 ms | 0.20 → 0.04 | – → –       | 1.47 GiB → 1.62 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 323.7 ms → 305.8 ms | 375.7 ms → 340.6 ms | 3.13 → 3.28 | 664.8 ms → 510.5 ms   | 327.1 MiB → 320.9 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 470.1 ms → 503.5 ms | 477.3 ms → 516.0 ms | 2.12 → 1.97 | 1245.3 ms → 1133.6 ms | 293.2 MiB → 286.3 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 313.9 ms → 293.0 ms | 315.4 ms → 298.1 ms | 3.17 → 3.40 | 507.3 ms → 451.7 ms   | 268.3 MiB → 277.4 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 453.3 ms → 532.8 ms | 459.4 ms → 576.8 ms | 2.22 → 1.95 | 987.2 ms → 814.8 ms   | 278.6 MiB → 260.9 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.86 ms → 1.93 ms | 4.76 ms → 3.58 ms | 8.26 ms → 5.97 ms | 1896.9 → 2779.1 | 146.3 MiB → 152.8 MiB |
| Node.js | WASM   | 8           | 10.2 ms → 7.63 ms | 19.0 ms → 14.5 ms | 19.5 ms → 15.6 ms | 779.6 → 966.2   | 161.4 MiB → 158.2 MiB |
| Bun     | Native | 8           | 4.21 ms → 2.41 ms | 7.03 ms → 3.99 ms | 9.14 ms → 6.13 ms | 1764.3 → 2735.0 | 97.6 MiB → 95.9 MiB   |
| Bun     | WASM   | 8           | 10.4 ms → 7.48 ms | 18.7 ms → 14.6 ms | 18.4 ms → 14.9 ms | 832.9 → 1029.2  | 167.6 MiB → 184.6 MiB |

## Measurement environments

| Release | Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | Date (UTC) |
| ------- | -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ---------- |
| v1.2.1  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S11            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S13            | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |

## Reproduce the report

The Benchmark report workflow reads the baseline measurements from the published release tag and measures the candidate. The benchmark-report artifact contains the report, its raw results and the updated README. Run these commands from the repository root to regenerate them. [Benchmark report workflow](../.github/workflows/benchmark-report.yml)

```sh
gh run download 49399265704 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
git show v1.2.1:docs/benchmark-results.json > published-benchmark-results.json
bun run bench:publish benchmark-results/* --published-baseline published-benchmark-results.json --readme README.md
```
