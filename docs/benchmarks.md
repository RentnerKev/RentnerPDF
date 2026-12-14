# RentnerPDF v1.3.0 vs v1.2.1 benchmarks

Each measurement reads **v1.2.1 → v1.3.0**. The baseline comes from the previous release’s published measurements. The candidate ran the corresponding workloads in a separate GitHub Actions run. Each release retains its own runner and benchmark harness. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.1 (`21b348e`)](https://github.com/RentnerKev/RentnerPDF/commit/21b348e11bfa350432bbbba5a1f8a4d5a16dac11) · [v1.3.0 (`86fd963`)](https://github.com/RentnerKev/RentnerPDF/commit/86fd9636f940eb0c50c905611927b13b779d01a8) · [Published baseline run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48531847623) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/49404381108) · [Raw results](benchmark-results.json)

The README performance table retains the published results for pdfmake 0.3.15 and React-PDF 4.9.2 on Node.js 24.22.3. [Performance table](../README.md#performance) · [Reference measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.34 ms → 0.48 ms | 0.61 ms → 0.75 ms | 6743.6 → 13642.3  | 178.7 ms → 169.0 ms | 123.9 MiB → 122.8 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.31 ms → 0.40 ms | 0.37 ms → 0.46 ms | 6172.7 → 8584.6   | 252.9 ms → 234.1 ms | 150.8 MiB → 145.0 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.14 ms → 0.18 ms | 0.17 ms → 0.22 ms | 12930.7 → 20370.4 | 51.1 ms → 55.4 ms   | 93.7 MiB → 93.4 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.23 ms | 0.23 ms → 0.31 ms | 6744.4 → 7207.6   | 109.4 ms → 85.2 ms  | 147.4 MiB → 133.8 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.08 ms → 1.18 ms | 1.37 ms → 1.67 ms | 1053.7 → 1195.0 | 179.3 ms → 171.9 ms | 141.1 MiB → 140.1 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.32 ms → 1.32 ms | 1.80 ms → 1.71 ms | 933.8 → 920.0   | 274.3 ms → 259.6 ms | 176.9 MiB → 176.8 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.80 ms → 0.85 ms | 0.89 ms → 1.00 ms | 1399.9 → 1465.0 | 54.2 ms → 48.7 ms   | 110.7 MiB → 111.6 MiB | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 0.99 ms → 1.03 ms | 1.50 ms → 1.50 ms | 1101.4 → 1058.6 | 124.7 ms → 100.5 ms | 152.2 MiB → 138.7 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median        | Warm p95           | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------ | ------------------ | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 36.5 ms → 50.3 ms  | 37.5 ms → 60.2 ms  | 26.6 → 18.7 | 229.5 ms → 231.2 ms | 176.6 MiB → 189.0 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 79.7 ms → 129.1 ms | 82.5 ms → 132.5 ms | 12.5 → 7.74 | 420.0 ms → 429.0 ms | 219.1 MiB → 222.8 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 41.9 ms → 50.0 ms  | 46.4 ms → 52.3 ms  | 26.6 → 20.0 | 98.1 ms → 103.8 ms  | 129.2 MiB → 126.3 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 81.6 ms → 134.2 ms | 89.4 ms → 145.0 ms | 12.3 → 7.49 | 264.6 ms → 290.9 ms | 192.1 MiB → 185.3 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 86.7 ms → 148.0 ms  | 113.1 ms → 169.4 ms | 11.3 → 6.99 | 268.6 ms → 422.3 ms | 207.3 MiB → 212.0 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 112.3 ms → 232.2 ms | 126.1 ms → 242.6 ms | 8.77 → 4.25 | 435.7 ms → 766.6 ms | 210.2 MiB → 213.0 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 79.1 ms → 152.0 ms  | 80.7 ms → 157.6 ms  | 12.6 → 6.43 | 159.4 ms → 247.0 ms | 164.4 MiB → 165.1 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 104.6 ms → 223.2 ms | 110.8 ms → 226.4 ms | 9.63 → 4.51 | 361.7 ms → 615.4 ms | 210.3 MiB → 195.2 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.79 ms → 2.06 ms | 2.17 ms → 2.26 ms | 651.5 → 572.1 | 197.5 ms → 184.6 ms | 189.2 MiB → 192.9 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.46 ms → 2.41 ms | 3.44 ms → 3.13 ms | 503.1 → 470.0 | 311.7 ms → 281.9 ms | 213.3 MiB → 199.8 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.68 ms → 2.60 ms | 1.97 ms → 2.87 ms | 772.6 → 412.4 | 64.0 ms → 57.5 ms   | 163.9 MiB → 165.3 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.45 ms → 2.26 ms | 4.00 ms → 3.26 ms | 477.9 → 493.5 | 159.9 ms → 138.4 ms | 165.3 MiB → 197.3 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.74 ms → 0.86 ms | 0.95 ms → 1.10 ms | 2250.5 → 2327.5 | 209.0 ms → 162.8 ms | 125.3 MiB → 122.2 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.88 ms → 0.95 ms | 1.14 ms → 1.17 ms | 1878.6 → 1557.9 | 261.3 ms → 231.0 ms | 165.1 MiB → 143.5 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.46 ms → 0.51 ms | 0.53 ms → 0.61 ms | 2641.9 → 2701.0 | 51.1 ms → 57.6 ms   | 89.4 MiB → 82.9 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.60 ms → 0.69 ms | 0.89 ms → 0.94 ms | 1981.6 → 1555.9 | 116.6 ms → 90.7 ms  | 147.9 MiB → 147.6 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.70 ms → 0.78 ms | 0.85 ms → 1.02 ms | 2110.6 → 2288.9 | 183.3 ms → 158.6 ms | 136.3 MiB → 133.6 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.87 ms → 0.88 ms | 1.29 ms → 1.13 ms | 1620.6 → 1701.1 | 273.3 ms → 237.0 ms | 171.2 MiB → 165.1 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.45 ms → 0.47 ms | 0.52 ms → 0.55 ms | 2686.8 → 2941.2 | 52.5 ms → 45.9 ms   | 110.3 MiB → 110.2 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.56 ms → 0.61 ms | 0.88 ms → 0.89 ms | 1933.2 → 2190.3 | 123.2 ms → 97.8 ms  | 152.3 MiB → 152.0 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 776.6 → 763.5   | 1.49 ms → 1.53 ms | 116.2 MiB → 114.7 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1336.4 → 1306.9 | 1.54 ms → 1.58 ms | 116.3 MiB → 115.2 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1748.1 → 1701.5 | 1.80 ms → 1.84 ms | 119.0 MiB → 119.5 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2008.2 → 1961.7 | 1.86 ms → 1.90 ms | 120.7 MiB → 119.2 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2082.3 → 2030.8 | 1.86 ms → 1.90 ms | 119.5 MiB → 118.2 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1620.8 → 1827.5 | 1.72 ms → 1.73 ms | 129.6 MiB → 128.6 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 549.0 → 532.8   | 2.77 ms → 2.69 ms | 183.9 MiB → 174.6 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 934.3 → 685.4   | 3.00 ms → 3.56 ms | 242.2 MiB → 213.2 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1098.7 → 877.6  | 3.61 ms → 3.78 ms | 323.2 MiB → 317.0 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1026.5 → 999.8  | 3.88 ms → 3.98 ms | 474.4 MiB → 443.9 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1028.8 → 981.8  | 3.89 ms → 4.07 ms | 789.7 MiB → 738.3 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1552.9 → 1504.0 | 2.56 ms → 2.64 ms | 341.0 MiB → 339.2 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 759.3 → 681.7   | 1.59 ms → 1.80 ms | 92.9 MiB → 89.8 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1245.9 → 1059.0 | 1.74 ms → 1.91 ms | 110.3 MiB → 109.3 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1387.5 → 1551.0 | 1.88 ms → 1.99 ms | 110.6 MiB → 109.5 MiB |
| Bun     | Native | 1,000    | 8                | Async   | 1509.6 → 1885.3 | 1.93 ms → 2.03 ms | 110.6 MiB → 109.5 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1551.4 → 1916.8 | 1.97 ms → 2.02 ms | 110.6 MiB → 109.5 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1813.5 → 1879.6 | 1.69 ms → 1.72 ms | 110.6 MiB → 109.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 543.6 → 523.6   | 3.41 ms → 3.33 ms | 195.1 MiB → 190.0 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 719.0 → 687.6   | 5.19 ms → 5.01 ms | 266.4 MiB → 262.6 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 620.9 → 610.4   | 6.41 ms → 6.52 ms | 338.7 MiB → 322.2 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 652.5 → 624.1   | 6.08 ms → 6.37 ms | 473.5 MiB → 421.1 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 461.0 → 504.6   | 8.27 ms → 7.89 ms | 741.4 MiB → 699.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1240.8 → 1186.9 | 3.20 ms → 3.30 ms | 402.9 MiB → 354.3 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1284.0 → 1275.2 | 0.73 ms → 0.76 ms | 1.14 ms → 1.14 ms   | 113.0 MiB → 111.6 MiB |
| Node.js | Native | 4           | 400      | 2698.4 → 2679.5 | 1.35 ms → 1.35 ms | 3.68 ms → 3.41 ms   | 117.1 MiB → 114.6 MiB |
| Node.js | Native | 16          | 400      | 3220.3 → 3174.1 | 4.59 ms → 4.81 ms | 9.95 ms → 9.82 ms   | 117.0 MiB → 116.5 MiB |
| Node.js | Native | 64          | 640      | 3330.7 → 3256.9 | 16.7 ms → 18.1 ms | 38.1 ms → 33.6 ms   | 134.1 MiB → 134.2 MiB |
| Node.js | WASM   | 1           | 400      | 812.6 → 813.0   | 0.98 ms → 0.99 ms | 2.87 ms → 2.90 ms   | 152.6 MiB → 154.2 MiB |
| Node.js | WASM   | 4           | 400      | 829.2 → 855.3   | 4.01 ms → 4.03 ms | 11.2 ms → 19.8 ms   | 161.1 MiB → 147.7 MiB |
| Node.js | WASM   | 16          | 400      | 839.7 → 822.7   | 15.9 ms → 16.1 ms | 45.1 ms → 51.7 ms   | 155.0 MiB → 161.5 MiB |
| Node.js | WASM   | 64          | 640      | 885.8 → 876.4   | 63.2 ms → 63.2 ms | 133.6 ms → 142.2 ms | 167.8 MiB → 168.4 MiB |
| Bun     | Native | 1           | 400      | 1286.2 → 1259.4 | 0.75 ms → 0.75 ms | 1.26 ms → 1.37 ms   | 110.6 MiB → 111.4 MiB |
| Bun     | Native | 4           | 400      | 2325.0 → 2298.5 | 1.43 ms → 1.51 ms | 4.88 ms → 4.24 ms   | 110.6 MiB → 111.4 MiB |
| Bun     | Native | 16          | 400      | 2604.6 → 2623.2 | 5.83 ms → 5.96 ms | 11.8 ms → 11.7 ms   | 110.6 MiB → 111.4 MiB |
| Bun     | Native | 64          | 640      | 3130.8 → 3121.5 | 18.2 ms → 18.9 ms | 33.7 ms → 31.0 ms   | 113.6 MiB → 111.8 MiB |
| Bun     | WASM   | 1           | 400      | 757.7 → 764.1   | 0.97 ms → 1.06 ms | 4.58 ms → 4.20 ms   | 178.2 MiB → 197.1 MiB |
| Bun     | WASM   | 4           | 400      | 804.7 → 803.0   | 3.93 ms → 4.41 ms | 11.8 ms → 8.10 ms   | 188.6 MiB → 195.2 MiB |
| Bun     | WASM   | 16          | 400      | 829.4 → 743.0   | 16.4 ms → 17.8 ms | 35.4 ms → 55.7 ms   | 173.3 MiB → 184.5 MiB |
| Bun     | WASM   | 64          | 640      | 886.9 → 879.8   | 62.5 ms → 63.0 ms | 121.6 ms → 113.1 ms | 201.6 MiB → 182.8 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median            | Warm p95               | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | ---------------------- | ---------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2665.4 ms → 3792.8 ms  | 2718.7 ms → 3823.3 ms  | 0.38 → 0.26 | – → –       | 1.47 GiB → 1.48 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 4916.3 ms → 9562.7 ms  | 4916.3 ms → 9562.7 ms  | 0.20 → 0.10 | – → –       | 1.95 GiB → 1.77 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 2350.0 ms → 3764.1 ms  | 2387.0 ms → 3820.2 ms  | 0.43 → 0.27 | – → –       | 1.37 GiB → 1.37 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 4934.2 ms → 10454.9 ms | 4934.2 ms → 10454.9 ms | 0.20 → 0.10 | – → –       | 1.47 GiB → 1.48 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 323.7 ms → 336.2 ms | 375.7 ms → 346.1 ms | 3.13 → 2.99 | 664.8 ms → 603.9 ms   | 327.1 MiB → 314.6 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 470.1 ms → 485.8 ms | 477.3 ms → 510.7 ms | 2.12 → 1.96 | 1245.3 ms → 1117.4 ms | 293.2 MiB → 285.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 313.9 ms → 325.7 ms | 315.4 ms → 331.9 ms | 3.17 → 3.07 | 507.3 ms → 473.7 ms   | 268.3 MiB → 268.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 453.3 ms → 466.9 ms | 459.4 ms → 472.2 ms | 2.22 → 2.05 | 987.2 ms → 846.4 ms   | 278.6 MiB → 265.7 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.86 ms → 1.40 ms | 4.76 ms → 2.72 ms | 8.26 ms → 4.79 ms | 1896.9 → 3742.4 | 146.3 MiB → 156.3 MiB |
| Node.js | WASM   | 8           | 10.2 ms → 6.11 ms | 19.0 ms → 11.0 ms | 19.5 ms → 12.1 ms | 779.6 → 1270.4  | 161.4 MiB → 178.0 MiB |
| Bun     | Native | 8           | 4.21 ms → 2.55 ms | 7.03 ms → 4.51 ms | 9.14 ms → 5.37 ms | 1764.3 → 3110.4 | 97.6 MiB → 95.4 MiB   |
| Bun     | WASM   | 8           | 10.4 ms → 6.39 ms | 18.7 ms → 11.4 ms | 18.4 ms → 11.7 ms | 832.9 → 1309.2  | 167.6 MiB → 194.9 MiB |

## Measurement environments

| Release | Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | Date (UTC) |
| ------- | -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ---------- |
| v1.2.1  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S6, S7         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S8, S9         | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |
| v1.2.1  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10 |
| v1.3.0  | S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-14 |

## Reproduce the report

The Benchmark report workflow reads the baseline measurements from the published release tag and measures the candidate. The benchmark-report artifact contains the report, its raw results and the updated README. Run these commands from the repository root to regenerate them. [Benchmark report workflow](../.github/workflows/benchmark-report.yml)

```sh
gh run download 49404381108 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
git show v1.2.1:docs/benchmark-results.json > published-benchmark-results.json
bun run bench:publish benchmark-results/* --published-baseline published-benchmark-results.json --readme README.md
```
