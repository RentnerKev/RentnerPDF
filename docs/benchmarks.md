# RentnerPDF v1.2.1 vs v1.2.0 benchmarks

Each measurement reads **v1.2.0 → v1.2.1**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.0 (`44c67f5`)](https://github.com/RentnerKev/RentnerPDF/commit/44c67f5ccc8a480f868201318bd91b063527825f) · [v1.2.1 (`7a8e6c6`)](https://github.com/RentnerKev/RentnerPDF/commit/7a8e6c671748dfb4e52732b4908ec56dbcafb30b) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48488290963) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.30 ms → 0.42 ms | 0.62 ms → 0.53 ms | 6057.7 → 8415.8  | 198.4 ms → 184.6 ms | 124.0 MiB → 124.0 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.34 ms → 0.39 ms | 0.45 ms → 0.53 ms | 6128.8 → 5685.8  | 251.6 ms → 261.5 ms | 143.9 MiB → 160.8 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.15 ms → 0.15 ms | 0.18 ms → 0.18 ms | 12494.0 → 8338.1 | 49.4 ms → 51.4 ms   | 93.9 MiB → 92.8 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.18 ms | 0.24 ms → 0.24 ms | 7774.1 → 7910.7  | 106.2 ms → 107.3 ms | 147.5 MiB → 147.0 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.21 ms → 1.28 ms | 1.46 ms → 1.49 ms | 1044.6 → 1021.5 | 184.8 ms → 190.2 ms | 141.4 MiB → 140.5 MiB | 24.4 KiB → 24.4 KiB |
| Node.js | WASM   | 1.57 ms → 1.64 ms | 2.13 ms → 2.38 ms | 810.2 → 799.4   | 301.0 ms → 285.2 ms | 174.6 MiB → 171.5 MiB | 24.4 KiB → 24.4 KiB |
| Bun     | Native | 0.90 ms → 0.94 ms | 1.12 ms → 1.10 ms | 1211.1 → 1200.1 | 56.4 ms → 55.9 ms   | 111.7 MiB → 93.3 MiB  | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 1.15 ms → 1.19 ms | 1.88 ms → 1.96 ms | 940.8 → 926.2   | 126.2 ms → 127.0 ms | 149.2 MiB → 149.3 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95           | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ------------------ | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 41.3 ms → 42.8 ms | 43.7 ms → 43.9 ms  | 24.4 → 23.3 | 235.1 ms → 234.2 ms | 177.3 MiB → 178.3 MiB | 285.9 KiB → 285.9 KiB |
| Node.js | WASM   | 89.1 ms → 89.6 ms | 91.5 ms → 96.7 ms  | 11.3 → 11.2 | 415.7 ms → 428.6 ms | 231.3 MiB → 219.6 MiB | 285.9 KiB → 285.9 KiB |
| Bun     | Native | 45.9 ms → 41.7 ms | 48.8 ms → 43.2 ms  | 24.4 → 23.7 | 103.3 ms → 103.6 ms | 126.2 MiB → 128.2 MiB | 285.9 KiB → 285.9 KiB |
| Bun     | WASM   | 88.3 ms → 89.0 ms | 99.3 ms → 100.2 ms | 11.3 → 11.3 | 273.5 ms → 277.1 ms | 196.5 MiB → 192.6 MiB | 285.9 KiB → 285.9 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 129.1 ms → 134.0 ms | 134.8 ms → 137.7 ms | 8.20 → 7.66 | 381.1 ms → 393.6 ms | 216.9 MiB → 223.0 MiB | 660.8 KiB → 660.8 KiB |
| Node.js | WASM   | 204.6 ms → 201.3 ms | 223.8 ms → 209.3 ms | 4.92 → 4.73 | 662.6 ms → 659.2 ms | 219.6 MiB → 214.0 MiB | 660.8 KiB → 660.8 KiB |
| Bun     | Native | 121.8 ms → 129.7 ms | 137.7 ms → 135.5 ms | 7.28 → 7.57 | 236.6 ms → 243.9 ms | 174.7 MiB → 178.6 MiB | 660.8 KiB → 660.8 KiB |
| Bun     | WASM   | 190.1 ms → 199.5 ms | 197.8 ms → 205.3 ms | 5.29 → 5.10 | 555.1 ms → 564.2 ms | 211.4 MiB → 206.9 MiB | 660.8 KiB → 660.8 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.85 ms → 1.94 ms | 2.12 ms → 2.33 ms | 609.6 → 579.0 | 198.2 ms → 205.1 ms | 189.5 MiB → 195.4 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.67 ms → 2.62 ms | 3.75 ms → 3.89 ms | 439.1 → 444.0 | 337.9 ms → 307.1 ms | 213.1 MiB → 225.5 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.79 ms → 1.84 ms | 2.00 ms → 2.07 ms | 688.4 → 685.5 | 63.8 ms → 64.8 ms   | 162.0 MiB → 159.6 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.58 ms → 2.76 ms | 3.78 ms → 4.40 ms | 464.9 → 433.1 | 159.7 ms → 161.1 ms | 163.8 MiB → 162.5 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.88 ms → 0.88 ms | 1.14 ms → 0.94 ms | 1850.1 → 1793.9 | 233.8 ms → 232.2 ms | 124.9 MiB → 125.5 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.97 ms → 0.98 ms | 1.31 ms → 1.39 ms | 1388.5 → 1361.8 | 333.5 ms → 331.0 ms | 169.0 MiB → 163.3 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.57 ms → 0.57 ms | 0.71 ms → 0.62 ms | 1766.8 → 1914.9 | 73.9 ms → 64.7 ms   | 88.4 MiB → 84.7 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.75 ms → 0.75 ms | 1.08 ms → 1.12 ms | 1439.8 → 1414.4 | 146.2 ms → 149.1 ms | 151.9 MiB → 150.9 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.85 ms → 0.86 ms | 1.02 ms → 1.11 ms | 1583.1 → 1372.8 | 226.9 ms → 239.7 ms | 135.7 MiB → 136.0 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.12 ms → 1.09 ms | 1.58 ms → 1.61 ms | 1192.9 → 1216.7 | 376.5 ms → 342.3 ms | 157.4 MiB → 164.9 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.58 ms → 0.58 ms | 0.74 ms → 0.68 ms | 1999.1 → 2014.1 | 64.7 ms → 64.8 ms   | 104.1 MiB → 89.7 MiB  | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.72 ms → 0.74 ms | 1.18 ms → 1.22 ms | 1593.2 → 1502.1 | 153.3 ms → 157.1 ms | 145.6 MiB → 144.2 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 671.2 → 714.6   | 1.74 ms → 1.65 ms | 114.8 MiB → 116.2 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1164.1 → 1225.7 | 1.80 ms → 1.75 ms | 118.4 MiB → 117.4 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1641.4 → 1596.8 | 1.98 ms → 2.03 ms | 120.1 MiB → 120.7 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1834.8 → 1769.9 | 2.04 ms → 2.09 ms | 119.7 MiB → 120.5 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1890.5 → 1853.9 | 2.06 ms → 2.11 ms | 120.3 MiB → 120.5 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1747.4 → 1702.6 | 1.86 ms → 1.90 ms | 133.4 MiB → 133.2 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 497.0 → 485.4   | 2.96 ms → 2.97 ms | 183.1 MiB → 183.4 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 849.1 → 846.0   | 3.30 ms → 3.25 ms | 232.3 MiB → 243.6 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 970.3 → 990.1   | 4.02 ms → 4.02 ms | 328.2 MiB → 305.7 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 827.5 → 874.3   | 4.81 ms → 4.57 ms | 478.9 MiB → 468.6 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 848.7 → 791.4   | 4.53 ms → 5.03 ms | 792.6 MiB → 790.5 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1370.4 → 1347.4 | 2.90 ms → 2.95 ms | 341.2 MiB → 367.5 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 720.9 → 720.9   | 1.76 ms → 1.73 ms | 101.4 MiB → 90.1 MiB  |
| Bun     | Native | 1,000    | 2                | Async   | 1235.4 → 1164.4 | 1.86 ms → 1.88 ms | 109.0 MiB → 94.9 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 1533.7 → 1567.0 | 2.21 ms → 2.11 ms | 109.0 MiB → 98.0 MiB  |
| Bun     | Native | 1,000    | 8                | Async   | 1684.8 → 1744.4 | 2.27 ms → 2.16 ms | 110.4 MiB → 100.0 MiB |
| Bun     | Native | 1,000    | 16               | Async   | 1732.3 → 1753.6 | 2.26 ms → 2.21 ms | 113.6 MiB → 106.4 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1718.1 → 1761.8 | 1.85 ms → 1.88 ms | 109.8 MiB → 105.2 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 496.3 → 499.5   | 3.86 ms → 3.73 ms | 203.3 MiB → 185.2 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 612.7 → 628.7   | 5.88 ms → 5.76 ms | 274.6 MiB → 253.8 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 531.0 → 542.7   | 7.48 ms → 7.31 ms | 352.5 MiB → 362.8 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 503.3 → 521.1   | 7.87 ms → 7.64 ms | 450.0 MiB → 469.9 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 469.0 → 460.0   | 8.43 ms → 8.66 ms | 738.8 MiB → 764.3 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1074.0 → 1053.0 | 3.69 ms → 3.75 ms | 381.2 MiB → 388.3 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1162.2 → 1117.2 | 0.83 ms → 0.86 ms | 1.20 ms → 1.49 ms   | 113.4 MiB → 110.7 MiB |
| Node.js | Native | 4           | 400      | 2418.3 → 2266.5 | 1.51 ms → 1.64 ms | 3.39 ms → 3.26 ms   | 115.0 MiB → 115.4 MiB |
| Node.js | Native | 16          | 400      | 2710.9 → 2617.1 | 5.53 ms → 5.72 ms | 12.7 ms → 11.5 ms   | 117.2 MiB → 117.5 MiB |
| Node.js | Native | 64          | 640      | 2833.5 → 2732.5 | 21.4 ms → 20.3 ms | 38.8 ms → 40.5 ms   | 132.7 MiB → 136.4 MiB |
| Node.js | WASM   | 1           | 400      | 722.0 → 696.5   | 1.13 ms → 1.16 ms | 3.36 ms → 6.48 ms   | 162.2 MiB → 150.2 MiB |
| Node.js | WASM   | 4           | 400      | 707.8 → 711.2   | 4.69 ms → 4.72 ms | 13.5 ms → 19.5 ms   | 169.2 MiB → 165.9 MiB |
| Node.js | WASM   | 16          | 400      | 707.7 → 698.8   | 18.8 ms → 19.2 ms | 70.3 ms → 55.1 ms   | 163.2 MiB → 153.3 MiB |
| Node.js | WASM   | 64          | 640      | 745.6 → 727.1   | 74.3 ms → 77.2 ms | 152.9 ms → 152.2 ms | 163.1 MiB → 173.9 MiB |
| Bun     | Native | 1           | 400      | 1100.3 → 1097.7 | 0.84 ms → 0.85 ms | 1.50 ms → 1.37 ms   | 109.0 MiB → 107.0 MiB |
| Bun     | Native | 4           | 400      | 2055.2 → 2065.5 | 1.68 ms → 1.73 ms | 4.42 ms → 4.49 ms   | 109.0 MiB → 107.0 MiB |
| Bun     | Native | 16          | 400      | 2040.4 → 2327.9 | 7.31 ms → 6.19 ms | 14.0 ms → 14.9 ms   | 111.3 MiB → 107.0 MiB |
| Bun     | Native | 64          | 640      | 2438.4 → 2576.0 | 24.3 ms → 23.2 ms | 41.1 ms → 37.3 ms   | 120.0 MiB → 113.8 MiB |
| Bun     | WASM   | 1           | 400      | 719.6 → 676.9   | 1.07 ms → 1.15 ms | 3.87 ms → 4.09 ms   | 182.5 MiB → 169.8 MiB |
| Bun     | WASM   | 4           | 400      | 687.4 → 713.9   | 4.68 ms → 4.48 ms | 14.5 ms → 14.0 ms   | 184.0 MiB → 195.8 MiB |
| Bun     | WASM   | 16          | 400      | 667.2 → 696.2   | 20.0 ms → 18.5 ms | 43.1 ms → 40.4 ms   | 170.6 MiB → 176.8 MiB |
| Bun     | WASM   | 64          | 640      | 742.4 → 731.0   | 73.2 ms → 76.9 ms | 158.3 ms → 157.6 ms | 194.8 MiB → 198.9 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2176.8 ms → 2198.7 ms | 2180.9 ms → 2221.5 ms | 0.46 → 0.45 | – → –       | 1.45 GiB → 1.42 GiB | 13.1 MiB → 13.1 MiB |
| Node.js | WASM   | 4143.0 ms → 4135.1 ms | 4143.0 ms → 4135.1 ms | 0.24 → 0.24 | – → –       | 1.73 GiB → 1.75 GiB | 13.1 MiB → 13.1 MiB |
| Bun     | Native | 2063.7 ms → 2156.0 ms | 2067.8 ms → 2159.3 ms | 0.48 → 0.46 | – → –       | 1.43 GiB → 1.35 GiB | 13.1 MiB → 13.1 MiB |
| Bun     | WASM   | 3993.2 ms → 4052.5 ms | 3993.2 ms → 4052.5 ms | 0.25 → 0.25 | – → –       | 1.59 GiB → 1.64 GiB | 13.1 MiB → 13.1 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 394.6 ms → 424.2 ms | 398.0 ms → 429.3 ms | 2.52 → 2.35 | 679.6 ms → 727.0 ms   | 335.4 MiB → 356.3 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 570.3 ms → 593.1 ms | 583.8 ms → 599.6 ms | 1.77 → 1.72 | 1280.4 ms → 1291.8 ms | 298.0 MiB → 307.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 391.2 ms → 422.4 ms | 396.6 ms → 424.6 ms | 2.56 → 2.39 | 551.0 ms → 591.2 ms   | 294.9 MiB → 310.9 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 528.1 ms → 555.8 ms | 535.8 ms → 567.2 ms | 1.85 → 1.80 | 913.3 ms → 945.3 ms   | 291.6 MiB → 294.4 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.96 ms → 2.48 ms | 4.78 ms → 3.97 ms | 8.92 ms → 7.54 ms | 1756.2 → 1932.9 | 146.4 MiB → 152.0 MiB |
| Node.js | WASM   | 8           | 12.0 ms → 12.4 ms | 22.9 ms → 24.2 ms | 23.5 ms → 24.3 ms | 645.4 → 626.4   | 179.1 MiB → 163.0 MiB |
| Bun     | Native | 8           | 3.44 ms → 3.17 ms | 5.43 ms → 4.75 ms | 8.83 ms → 7.80 ms | 1811.3 → 1872.7 | 108.8 MiB → 97.3 MiB  |
| Bun     | WASM   | 8           | 13.0 ms → 13.2 ms | 21.4 ms → 22.0 ms | 22.6 ms → 23.2 ms | 674.3 → 662.0   | 176.9 MiB → 169.3 MiB |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.2.0 (UTC) | v1.2.1 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |
| S4             | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |
| S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |
| S8, S9         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |
| S11            | ubuntu26 20261129.15.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |
| S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |
| S13            | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-10   | 2026-12-10   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 48488290963 --pattern 'benchmark-results-*' --dir benchmark-pairs
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-pairs/* --readme README.md
```
