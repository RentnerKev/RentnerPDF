# RentnerPDF v1.3.0 vs v1.2.1 benchmarks

Each measurement reads **v1.2.1 → v1.3.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.2.1 (`bd57c5a`)](https://github.com/RentnerKev/RentnerPDF/commit/bd57c5ad5dd49fb2581af11747405122f92cb3d0) · [v1.3.0 (`34c9286`)](https://github.com/RentnerKev/RentnerPDF/commit/34c92868cb3e446624fd38a39b4413faeed53363) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/49504622041) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.2.1 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.27 ms → 0.32 ms | 0.59 ms → 0.48 ms | 6725.5 → 7112.7  | 178.7 ms → 184.7 ms | 123.9 MiB → 120.6 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.33 ms → 0.31 ms | 0.42 ms → 0.36 ms | 5906.0 → 5794.1  | 256.9 ms → 241.3 ms | 152.3 MiB → 146.4 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.14 ms → 0.14 ms | 0.18 ms → 0.17 ms | 9960.5 → 13192.7 | 54.5 ms → 50.0 ms   | 77.8 MiB → 75.8 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.23 ms → 0.23 ms | 6988.3 → 7486.7  | 108.2 ms → 93.4 ms  | 147.1 MiB → 131.2 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.07 ms → 1.02 ms | 1.30 ms → 1.22 ms | 1192.4 → 1216.9 | 182.1 ms → 184.3 ms | 141.7 MiB → 139.1 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.31 ms → 1.30 ms | 1.74 ms → 1.80 ms | 826.9 → 972.5   | 272.9 ms → 267.8 ms | 179.1 MiB → 180.1 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.81 ms → 0.75 ms | 0.97 ms → 0.86 ms | 1401.4 → 1542.2 | 52.2 ms → 51.4 ms   | 93.5 MiB → 89.7 MiB   | 24.5 KiB → 24.5 KiB |
| Bun     | WASM   | 0.99 ms → 0.98 ms | 1.48 ms → 1.43 ms | 1097.5 → 1120.0 | 124.8 ms → 111.7 ms | 147.4 MiB → 165.7 MiB | 24.5 KiB → 24.5 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 36.2 ms → 29.7 ms | 37.2 ms → 31.4 ms | 27.7 → 33.8 | 223.6 ms → 221.3 ms | 177.3 MiB → 179.3 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 79.4 ms → 59.8 ms | 82.3 ms → 62.4 ms | 12.6 → 16.7 | 414.3 ms → 372.5 ms | 227.4 MiB → 213.0 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 35.8 ms → 29.4 ms | 37.4 ms → 31.2 ms | 27.9 → 34.0 | 97.0 ms → 89.5 ms   | 130.7 MiB → 127.6 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 80.7 ms → 65.4 ms | 90.0 ms → 72.4 ms | 12.4 → 15.3 | 263.4 ms → 236.1 ms | 191.7 MiB → 205.1 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 131.2 ms → 111.1 ms | 143.7 ms → 115.1 ms | 7.23 → 9.01 | 460.5 ms → 395.3 ms | 210.8 MiB → 191.4 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 192.2 ms → 162.0 ms | 196.8 ms → 166.2 ms | 5.29 → 6.25 | 739.0 ms → 675.2 ms | 206.3 MiB → 206.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 129.6 ms → 105.3 ms | 145.9 ms → 110.5 ms | 8.01 → 9.43 | 235.4 ms → 225.9 ms | 165.8 MiB → 155.9 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 178.3 ms → 156.0 ms | 181.8 ms → 164.2 ms | 5.65 → 6.52 | 606.6 ms → 548.5 ms | 202.3 MiB → 193.2 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.55 ms → 1.54 ms | 2.00 ms → 1.95 ms | 650.9 → 664.7 | 196.4 ms → 191.6 ms | 190.0 MiB → 186.2 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.28 ms → 2.24 ms | 3.24 ms → 3.16 ms | 490.2 → 484.6 | 302.4 ms → 300.8 ms | 226.9 MiB → 222.0 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.56 ms → 1.54 ms | 2.04 ms → 2.52 ms | 793.8 → 645.6 | 62.4 ms → 65.9 ms   | 120.2 MiB → 115.8 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.19 ms → 2.34 ms | 3.20 ms → 3.72 ms | 526.0 → 477.0 | 161.8 ms → 151.4 ms | 169.5 MiB → 182.2 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.79 ms → 0.74 ms | 1.01 ms → 0.77 ms | 2271.5 → 2380.5 | 184.3 ms → 181.7 ms | 125.4 MiB → 123.8 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.77 ms → 0.79 ms | 1.00 ms → 1.02 ms | 1858.4 → 1869.3 | 260.3 ms → 252.1 ms | 155.0 MiB → 147.2 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.46 ms → 0.46 ms | 0.50 ms → 0.50 ms | 2760.8 → 2744.1 | 50.1 ms → 50.9 ms   | 86.5 MiB → 85.8 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.59 ms → 0.61 ms | 0.83 ms → 0.87 ms | 1932.1 → 1777.7 | 115.4 ms → 103.7 ms | 147.8 MiB → 137.0 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.68 ms → 0.68 ms | 0.79 ms → 0.81 ms | 2100.6 → 2146.6 | 178.3 ms → 183.4 ms | 136.5 MiB → 134.6 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.83 ms → 0.83 ms | 1.13 ms → 1.10 ms | 1606.7 → 1653.2 | 265.8 ms → 256.0 ms | 167.3 MiB → 161.9 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.44 ms → 0.46 ms | 0.52 ms → 0.57 ms | 2594.7 → 2245.3 | 50.4 ms → 57.6 ms   | 92.4 MiB → 88.6 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.56 ms → 0.57 ms | 0.86 ms → 0.88 ms | 1927.6 → 1955.1 | 122.3 ms → 109.3 ms | 144.3 MiB → 143.5 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 579.9 → 614.6   | 2.03 ms → 1.92 ms | 115.6 MiB → 113.6 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 978.9 → 1015.2  | 2.11 ms → 2.06 ms | 117.6 MiB → 115.8 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1276.2 → 1316.0 | 2.47 ms → 2.41 ms | 120.2 MiB → 116.7 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1485.5 → 1498.7 | 2.56 ms → 2.48 ms | 119.8 MiB → 118.8 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1353.9 → 1525.4 | 2.58 ms → 2.52 ms | 120.7 MiB → 133.9 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1243.8 → 1398.5 | 2.34 ms → 2.26 ms | 132.6 MiB → 128.6 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 415.1 → 423.0   | 3.73 ms → 3.46 ms | 182.7 MiB → 183.0 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 698.4 → 720.1   | 4.01 ms → 3.87 ms | 229.4 MiB → 225.7 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 783.7 → 799.3   | 5.09 ms → 4.98 ms | 299.6 MiB → 328.8 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 695.2 → 781.7   | 5.71 ms → 5.08 ms | 467.2 MiB → 439.6 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 702.4 → 682.7   | 5.66 ms → 5.84 ms | 790.6 MiB → 824.5 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1124.8 → 1141.7 | 3.53 ms → 3.48 ms | 360.3 MiB → 346.6 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 579.0 → 614.0   | 2.16 ms → 2.03 ms | 92.7 MiB → 87.8 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 939.2 → 1014.8  | 2.35 ms → 2.19 ms | 106.5 MiB → 96.4 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 1239.2 → 1293.0 | 2.63 ms → 2.54 ms | 106.5 MiB → 95.1 MiB  |
| Bun     | Native | 1,000    | 8                | Async   | 1359.3 → 1433.9 | 2.74 ms → 2.65 ms | 106.5 MiB → 95.9 MiB  |
| Bun     | Native | 1,000    | 16               | Async   | 1226.4 → 1463.8 | 2.77 ms → 2.61 ms | 106.5 MiB → 99.3 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1264.7 → 1431.8 | 2.32 ms → 2.24 ms | 106.5 MiB → 103.6 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 418.4 → 419.0   | 4.56 ms → 4.24 ms | 185.1 MiB → 185.9 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 514.8 → 526.1   | 6.77 ms → 6.64 ms | 254.9 MiB → 248.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 443.2 → 467.6   | 8.95 ms → 8.51 ms | 330.1 MiB → 298.4 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 477.2 → 453.0   | 8.28 ms → 8.79 ms | 447.5 MiB → 422.7 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 404.1 → 350.8   | 9.84 ms → 11.4 ms | 767.8 MiB → 685.1 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 900.7 → 899.1   | 4.41 ms → 4.42 ms | 394.3 MiB → 353.0 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1020.9 → 1003.6 | 0.91 ms → 0.98 ms | 1.61 ms → 1.52 ms   | 112.8 MiB → 111.7 MiB |
| Node.js | Native | 4           | 400      | 1898.8 → 2024.6 | 1.95 ms → 1.82 ms | 4.36 ms → 4.35 ms   | 116.0 MiB → 114.2 MiB |
| Node.js | Native | 16          | 400      | 2247.0 → 2375.7 | 6.59 ms → 6.37 ms | 12.9 ms → 13.7 ms   | 117.3 MiB → 115.0 MiB |
| Node.js | Native | 64          | 640      | 2379.2 → 2452.2 | 25.6 ms → 23.8 ms | 45.9 ms → 48.3 ms   | 135.5 MiB → 133.6 MiB |
| Node.js | WASM   | 1           | 400      | 594.5 → 603.0   | 1.34 ms → 1.30 ms | 4.17 ms → 3.88 ms   | 159.1 MiB → 147.3 MiB |
| Node.js | WASM   | 4           | 400      | 613.3 → 633.3   | 5.40 ms → 5.12 ms | 16.0 ms → 17.2 ms   | 156.6 MiB → 147.6 MiB |
| Node.js | WASM   | 16          | 400      | 666.0 → 641.3   | 21.4 ms → 21.0 ms | 42.9 ms → 95.9 ms   | 156.0 MiB → 144.6 MiB |
| Node.js | WASM   | 64          | 640      | 657.8 → 677.1   | 84.8 ms → 82.1 ms | 173.9 ms → 179.4 ms | 179.9 MiB → 188.1 MiB |
| Bun     | Native | 1           | 400      | 887.7 → 934.5   | 1.00 ms → 0.98 ms | 2.65 ms → 2.10 ms   | 95.2 MiB → 90.8 MiB   |
| Bun     | Native | 4           | 400      | 1688.3 → 1760.7 | 2.03 ms → 2.00 ms | 5.89 ms → 5.12 ms   | 99.2 MiB → 97.4 MiB   |
| Bun     | Native | 16          | 400      | 1842.6 → 1973.5 | 8.27 ms → 7.97 ms | 16.1 ms → 16.5 ms   | 102.5 MiB → 99.1 MiB  |
| Bun     | Native | 64          | 640      | 2209.8 → 2297.8 | 28.3 ms → 28.6 ms | 44.2 ms → 43.1 ms   | 110.9 MiB → 109.3 MiB |
| Bun     | WASM   | 1           | 400      | 580.6 → 577.6   | 1.28 ms → 1.50 ms | 6.69 ms → 5.19 ms   | 166.2 MiB → 178.1 MiB |
| Bun     | WASM   | 4           | 400      | 585.1 → 594.4   | 5.22 ms → 5.27 ms | 23.3 ms → 17.6 ms   | 164.4 MiB → 177.1 MiB |
| Bun     | WASM   | 16          | 400      | 609.6 → 586.0   | 20.3 ms → 24.1 ms | 59.6 ms → 51.5 ms   | 162.9 MiB → 184.7 MiB |
| Bun     | WASM   | 64          | 640      | 663.9 → 628.2   | 82.3 ms → 89.0 ms | 177.1 ms → 182.9 ms | 197.4 MiB → 178.4 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 2412.1 ms → 1824.5 ms | 2528.4 ms → 1884.9 ms | 0.41 → 0.55 | – → –       | 1.43 GiB → 1.45 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 4178.7 ms → 3425.4 ms | 4178.7 ms → 3484.2 ms | 0.24 → 0.29 | – → –       | 1.76 GiB → 1.76 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 2145.9 ms → 1804.2 ms | 2146.6 ms → 1816.8 ms | 0.47 → 0.55 | – → –       | 1.41 GiB → 1.32 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 4509.6 ms → 3589.0 ms | 4509.6 ms → 3593.8 ms | 0.22 → 0.28 | – → –       | 1.52 GiB → 1.47 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 320.9 ms → 263.8 ms | 352.2 ms → 268.1 ms | 2.89 → 3.83 | 645.9 ms → 582.7 ms   | 321.2 MiB → 298.7 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 469.0 ms → 394.3 ms | 481.5 ms → 396.9 ms | 2.15 → 2.52 | 1250.6 ms → 1106.7 ms | 294.2 MiB → 279.9 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 332.1 ms → 261.5 ms | 354.5 ms → 268.6 ms | 3.20 → 3.84 | 486.4 ms → 418.3 ms   | 279.2 MiB → 261.5 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 445.4 ms → 385.0 ms | 472.1 ms → 393.9 ms | 2.24 → 2.63 | 947.8 ms → 846.4 ms   | 276.2 MiB → 256.1 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.88 ms → 1.55 ms | 3.33 ms → 2.55 ms | 6.08 ms → 5.36 ms | 2800.9 → 3177.9 | 160.8 MiB → 154.7 MiB |
| Node.js | WASM   | 8           | 7.55 ms → 7.45 ms | 13.9 ms → 13.4 ms | 15.3 ms → 14.7 ms | 989.2 → 1029.8  | 164.1 MiB → 165.8 MiB |
| Bun     | Native | 8           | 3.03 ms → 2.66 ms | 4.69 ms → 4.55 ms | 6.74 ms → 5.64 ms | 2387.0 → 2703.8 | 97.5 MiB → 97.2 MiB   |
| Bun     | WASM   | 8           | 7.16 ms → 7.04 ms | 13.9 ms → 12.6 ms | 14.2 ms → 13.9 ms | 1082.7 → 1106.2 | 186.5 MiB → 176.4 MiB |

## README projection

The README table keeps the published v1.2.1 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.2.1 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.0, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.2.1 HTTP values were themselves projected for the v1.2.0 runner. [Published v1.2.1 results](https://github.com/RentnerKev/RentnerPDF/blob/bd57c5ad5dd49fb2581af11747405122f92cb3d0/README.md#performance)

| Focus area                                          | Published v1.2.1         | Re-measured v1.2.1       | Factors        | Projected v1.3.0         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1620.8 docs/s, 129.6 MiB | 1243.8 docs/s, 132.6 MiB | ×1.303, ×0.977 | 1822.4 docs/s, 125.6 MiB |
| HTTP invoice server, timer drift p99                | 1.58 ms at 3050.0 PDFs/s | 1.88 ms at 2800.9 PDFs/s | ×0.840, ×1.089 | 1.30 ms at 3460.5 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 323.7 ms, 327.1 MiB      | 320.9 ms, 321.2 MiB      | ×1.009, ×1.018 | 266.1 ms, 304.2 MiB      |
| 100-page text report                                | 36.5 ms, 176.6 MiB       | 36.2 ms, 177.3 MiB       | ×1.008, ×0.996 | 29.9 ms, 178.6 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.2.1 (UTC) | v1.3.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |
| S4             | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |
| S6, S7         | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |
| S8, S9         | ubuntu26 20261129.15.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |
| S11            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |
| S12            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |
| S13            | ubuntu26 20261129.15.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.4.5 | 2026-12-15   | 2026-12-15   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 49504622041 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
