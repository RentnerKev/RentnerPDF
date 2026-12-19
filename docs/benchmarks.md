# RentnerPDF v1.3.1 vs v1.3.0 benchmarks

Each measurement reads **v1.3.0 → v1.3.1**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.0 (`f12ccef`)](https://github.com/RentnerKev/RentnerPDF/commit/f12ccefbdd884beb34d50e3e5c591f5417ec5518) · [v1.3.1 (`37add9c`)](https://github.com/RentnerKev/RentnerPDF/commit/37add9caf0626e6c431261fc243202669c1b20b7) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/50516759484) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.0 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.53 ms → 0.40 ms | 0.82 ms → 0.58 ms | 5230.0 → 5613.5 | 241.3 ms → 238.0 ms | 122.1 MiB → 122.9 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.60 ms → 0.54 ms | 0.68 ms → 0.66 ms | 4208.7 → 4740.3 | 340.6 ms → 325.6 ms | 143.6 MiB → 144.6 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.18 ms → 0.19 ms | 0.23 ms → 0.24 ms | 6439.6 → 6086.5 | 63.4 ms → 61.5 ms   | 71.5 MiB → 71.7 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.25 ms → 0.21 ms | 0.37 ms → 0.31 ms | 5176.7 → 4600.4 | 120.4 ms → 123.3 ms | 113.8 MiB → 114.2 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.43 ms → 1.67 ms | 1.68 ms → 2.25 ms | 976.5 → 940.2   | 241.0 ms → 245.8 ms | 140.3 MiB → 140.8 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.87 ms → 1.88 ms | 2.68 ms → 2.95 ms | 729.7 → 722.2   | 355.4 ms → 376.1 ms | 160.8 MiB → 169.3 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.93 ms → 1.03 ms | 1.16 ms → 1.30 ms | 1176.4 → 1006.8 | 65.4 ms → 80.8 ms   | 90.4 MiB → 91.5 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 1.27 ms → 1.24 ms | 2.08 ms → 2.05 ms | 912.8 → 910.6   | 146.1 ms → 152.2 ms | 121.8 MiB → 123.6 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 37.0 ms → 36.9 ms | 38.6 ms → 37.6 ms | 26.3 → 27.1 | 290.6 ms → 290.8 ms | 175.3 MiB → 178.6 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 74.9 ms → 76.2 ms | 78.9 ms → 81.5 ms | 13.4 → 13.3 | 485.5 ms → 507.5 ms | 221.7 MiB → 215.6 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 37.0 ms → 36.6 ms | 38.4 ms → 37.7 ms | 27.1 → 26.3 | 109.5 ms → 113.5 ms | 116.6 MiB → 119.8 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 78.1 ms → 78.3 ms | 85.7 ms → 87.9 ms | 12.9 → 12.7 | 290.5 ms → 311.3 ms | 180.6 MiB → 181.0 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 114.7 ms → 107.8 ms | 123.7 ms → 110.2 ms | 8.76 → 9.36 | 378.8 ms → 376.9 ms | 195.8 MiB → 195.6 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 158.8 ms → 161.4 ms | 167.2 ms → 165.6 ms | 6.34 → 6.29 | 646.6 ms → 662.0 ms | 192.5 MiB → 205.4 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 101.0 ms → 112.4 ms | 103.0 ms → 117.4 ms | 9.86 → 9.05 | 203.7 ms → 206.4 ms | 156.8 MiB → 156.3 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 144.5 ms → 146.5 ms | 149.6 ms → 150.1 ms | 6.87 → 6.86 | 496.4 ms → 493.7 ms | 158.5 MiB → 161.5 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 2.24 ms → 2.26 ms | 2.55 ms → 2.66 ms | 538.0 → 522.9 | 260.4 ms → 257.7 ms | 192.3 MiB → 195.0 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.99 ms → 3.06 ms | 4.39 ms → 4.39 ms | 384.4 → 382.0 | 390.4 ms → 407.2 ms | 212.7 MiB → 223.8 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 2.93 ms → 2.20 ms | 3.14 ms → 3.28 ms | 375.4 → 623.3 | 77.0 ms → 79.6 ms   | 108.9 MiB → 111.7 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 3.09 ms → 2.73 ms | 4.88 ms → 4.18 ms | 408.3 → 435.3 | 189.1 ms → 196.5 ms | 158.0 MiB → 165.1 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.19 ms → 1.04 ms | 1.46 ms → 1.10 ms | 1630.9 → 1786.2 | 243.6 ms → 243.0 ms | 123.9 MiB → 124.4 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.36 ms → 1.24 ms | 1.81 ms → 1.63 ms | 1266.4 → 1319.1 | 331.5 ms → 337.5 ms | 156.3 MiB → 153.0 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.61 ms → 0.62 ms | 0.80 ms → 0.84 ms | 1214.9 → 2041.2 | 73.9 ms → 63.0 ms   | 77.2 MiB → 77.5 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.81 ms → 0.85 ms | 1.27 ms → 1.26 ms | 1560.1 → 1445.2 | 130.6 ms → 136.9 ms | 130.8 MiB → 128.7 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 1.05 ms → 1.05 ms | 1.32 ms → 1.29 ms | 1381.1 → 1543.2 | 244.1 ms → 249.0 ms | 133.5 MiB → 134.6 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.27 ms → 1.28 ms | 1.77 ms → 1.80 ms | 1205.8 → 1206.7 | 345.9 ms → 353.5 ms | 167.0 MiB → 167.7 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.61 ms → 0.60 ms | 0.77 ms → 0.73 ms | 1962.9 → 1967.8 | 63.1 ms → 63.7 ms   | 84.9 MiB → 86.5 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.78 ms → 0.78 ms | 1.37 ms → 1.41 ms | 1517.0 → 1550.3 | 142.0 ms → 146.5 ms | 135.2 MiB → 132.6 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 568.3 → 620.8   | 2.08 ms → 1.92 ms | 114.2 MiB → 114.6 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 873.2 → 1002.3  | 2.28 ms → 2.12 ms | 117.6 MiB → 115.1 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1278.4 → 1237.0 | 2.51 ms → 2.55 ms | 118.4 MiB → 120.2 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1439.0 → 1409.2 | 2.59 ms → 2.64 ms | 117.3 MiB → 119.2 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1485.8 → 1449.4 | 2.61 ms → 2.66 ms | 127.3 MiB → 133.9 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1302.8 → 1337.6 | 2.36 ms → 2.38 ms | 131.6 MiB → 129.7 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 415.8 → 414.4   | 3.54 ms → 3.57 ms | 177.3 MiB → 190.1 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 706.2 → 690.5   | 3.90 ms → 4.02 ms | 219.5 MiB → 239.6 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 752.9 → 746.3   | 5.30 ms → 5.34 ms | 318.3 MiB → 332.0 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 705.9 → 690.3   | 5.64 ms → 5.77 ms | 458.9 MiB → 473.7 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 682.6 → 598.1   | 5.83 ms → 6.44 ms | 758.3 MiB → 774.4 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1045.7 → 1026.8 | 3.80 ms → 3.87 ms | 334.2 MiB → 343.2 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 619.8 → 611.5   | 1.98 ms → 2.05 ms | 84.4 MiB → 87.3 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1032.2 → 1004.8 | 2.11 ms → 2.23 ms | 88.1 MiB → 90.5 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1271.4 → 1268.5 | 2.61 ms → 2.64 ms | 92.3 MiB → 94.0 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1395.0 → 1405.0 | 2.68 ms → 2.70 ms | 95.8 MiB → 93.7 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 1474.5 → 1460.7 | 2.63 ms → 2.68 ms | 96.3 MiB → 98.6 MiB   |
| Bun     | Native | 10,000   | 4                | Async   | 1320.9 → 1394.6 | 2.31 ms → 2.33 ms | 106.1 MiB → 103.9 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 398.8 → 435.9   | 3.88 ms → 3.75 ms | 142.9 MiB → 141.5 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 576.2 → 567.1   | 5.79 ms → 5.90 ms | 220.1 MiB → 200.2 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 481.7 → 483.0   | 8.14 ms → 8.19 ms | 288.2 MiB → 295.7 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 428.0 → 420.3   | 9.21 ms → 9.43 ms | 439.7 MiB → 480.9 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 271.9 → 267.5   | 14.6 ms → 14.8 ms | 706.2 MiB → 735.3 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 927.2 → 917.4   | 4.28 ms → 4.33 ms | 336.7 MiB → 338.2 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1083.6 → 1032.0 | 0.85 ms → 0.93 ms | 1.53 ms → 1.54 ms   | 110.2 MiB → 112.3 MiB |
| Node.js | Native | 4           | 400      | 1948.2 → 1897.6 | 1.85 ms → 1.93 ms | 4.55 ms → 4.91 ms   | 113.8 MiB → 116.0 MiB |
| Node.js | Native | 16          | 400      | 2279.3 → 2113.6 | 6.58 ms → 7.57 ms | 13.0 ms → 12.7 ms   | 116.1 MiB → 115.8 MiB |
| Node.js | Native | 64          | 640      | 2321.7 → 2249.9 | 26.8 ms → 26.1 ms | 45.7 ms → 55.8 ms   | 134.6 MiB → 134.1 MiB |
| Node.js | WASM   | 1           | 400      | 660.6 → 622.9   | 1.22 ms → 1.25 ms | 3.90 ms → 4.16 ms   | 147.2 MiB → 157.5 MiB |
| Node.js | WASM   | 4           | 400      | 656.1 → 621.6   | 4.93 ms → 5.23 ms | 31.7 ms → 17.0 ms   | 151.3 MiB → 156.5 MiB |
| Node.js | WASM   | 16          | 400      | 638.1 → 614.6   | 20.7 ms → 20.5 ms | 61.9 ms → 70.0 ms   | 145.7 MiB → 167.6 MiB |
| Node.js | WASM   | 64          | 640      | 691.8 → 672.9   | 80.4 ms → 81.8 ms | 172.7 ms → 177.5 ms | 174.2 MiB → 174.1 MiB |
| Bun     | Native | 1           | 400      | 950.1 → 918.8   | 0.94 ms → 0.97 ms | 2.42 ms → 2.90 ms   | 83.1 MiB → 84.7 MiB   |
| Bun     | Native | 4           | 400      | 1721.7 → 1683.3 | 1.99 ms → 2.10 ms | 5.75 ms → 6.07 ms   | 86.6 MiB → 93.7 MiB   |
| Bun     | Native | 16          | 400      | 1954.7 → 1880.9 | 7.51 ms → 8.17 ms | 13.4 ms → 15.0 ms   | 90.8 MiB → 90.8 MiB   |
| Bun     | Native | 64          | 640      | 2257.1 → 2121.3 | 26.7 ms → 28.6 ms | 44.1 ms → 47.2 ms   | 99.1 MiB → 102.0 MiB  |
| Bun     | WASM   | 1           | 400      | 622.6 → 646.8   | 1.41 ms → 1.21 ms | 3.92 ms → 4.64 ms   | 138.6 MiB → 133.6 MiB |
| Bun     | WASM   | 4           | 400      | 651.7 → 654.2   | 5.06 ms → 4.73 ms | 13.8 ms → 15.8 ms   | 133.1 MiB → 136.9 MiB |
| Bun     | WASM   | 16          | 400      | 649.3 → 648.7   | 21.5 ms → 21.1 ms | 48.3 ms → 46.2 ms   | 141.9 MiB → 139.3 MiB |
| Bun     | WASM   | 64          | 640      | 700.6 → 716.1   | 77.7 ms → 77.5 ms | 160.1 ms → 164.0 ms | 144.6 MiB → 142.7 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1575.9 ms → 1576.3 ms | 1721.3 ms → 1583.0 ms | 0.63 → 0.63 | – → –       | 1.40 GiB → 1.40 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 2941.2 ms → 2971.3 ms | 2949.8 ms → 2974.4 ms | 0.34 → 0.34 | – → –       | 1.75 GiB → 1.72 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1676.7 ms → 1536.2 ms | 1698.4 ms → 1539.8 ms | 0.60 → 0.65 | – → –       | 1.40 GiB → 1.30 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 2941.4 ms → 2979.6 ms | 2955.3 ms → 2998.8 ms | 0.34 → 0.34 | – → –       | 1.62 GiB → 1.47 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 279.7 ms → 267.5 ms | 283.0 ms → 283.7 ms | 3.56 → 3.43 | 583.9 ms → 592.9 ms   | 310.7 MiB → 316.7 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 396.2 ms → 400.1 ms | 399.9 ms → 402.6 ms | 2.46 → 2.49 | 1141.3 ms → 1143.7 ms | 280.6 MiB → 273.8 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 276.5 ms → 264.6 ms | 308.6 ms → 268.9 ms | 3.31 → 3.78 | 419.0 ms → 416.3 ms   | 271.2 MiB → 244.7 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 369.6 ms → 377.0 ms | 376.8 ms → 384.8 ms | 2.72 → 2.62 | 799.8 ms → 803.6 ms   | 228.6 MiB → 231.0 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.49 ms → 2.06 ms | 4.04 ms → 4.04 ms | 7.65 ms → 6.82 ms | 2144.5 → 2314.6 | 146.9 MiB → 147.5 MiB |
| Node.js | WASM   | 8           | 9.59 ms → 10.0 ms | 19.0 ms → 19.1 ms | 19.0 ms → 19.4 ms | 800.0 → 787.8   | 157.4 MiB → 180.4 MiB |
| Bun     | Native | 8           | 4.53 ms → 3.45 ms | 6.97 ms → 5.60 ms | 9.50 ms → 7.36 ms | 1749.1 → 2032.9 | 92.3 MiB → 93.1 MiB   |
| Bun     | WASM   | 8           | 10.7 ms → 10.3 ms | 18.9 ms → 18.1 ms | 17.2 ms → 17.6 ms | 888.9 → 876.2   | 137.5 MiB → 136.8 MiB |

## README projection

The README table keeps the published v1.3.0 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.0 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.1, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.0 values were themselves projected onto the published v1.2.1 run. [Published v1.3.0 results](https://github.com/RentnerKev/RentnerPDF/blob/f12ccefbdd884beb34d50e3e5c591f5417ec5518/README.md#performance)

| Focus area                                          | Published v1.3.0         | Re-measured v1.3.0       | Factors        | Projected v1.3.1         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1822.4 docs/s, 125.6 MiB | 1302.8 docs/s, 131.6 MiB | ×1.399, ×0.955 | 1871.1 docs/s, 123.9 MiB |
| HTTP invoice server, timer drift p99                | 1.30 ms at 3460.5 PDFs/s | 2.49 ms at 2144.5 PDFs/s | ×0.524, ×1.614 | 1.08 ms at 3735.0 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 266.1 ms, 304.2 MiB      | 279.7 ms, 310.7 MiB      | ×0.952, ×0.979 | 254.5 ms, 310.0 MiB      |
| 100-page text report                                | 29.9 ms, 178.6 MiB       | 37.0 ms, 175.3 MiB       | ×0.809, ×1.019 | 29.8 ms, 182.0 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                               | RAM       | Runtimes                   | v1.3.0 (UTC) | v1.3.1 (UTC) |
| -------------- | ---------------------- | ------------ | ----------------------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |
| S11            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)                      | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-19   | 2026-12-19   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 50516759484 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
