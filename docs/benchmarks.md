# RentnerPDF v1.3.2 vs v1.3.1 benchmarks

Each measurement reads **v1.3.1 → v1.3.2**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.1 (`db406a1`)](https://github.com/RentnerKev/RentnerPDF/commit/db406a1cbb358f449a284f9d01246641045a3c6b) · [v1.3.2 (`fc2608a`)](https://github.com/RentnerKev/RentnerPDF/commit/fc2608af9c653fca012300174b34d3444d561cd1) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/50801290962) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.1 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.28 ms → 0.28 ms | 0.61 ms → 0.47 ms | 6496.2 → 8215.5  | 181.2 ms → 193.4 ms | 123.5 MiB → 123.8 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.32 ms → 0.32 ms | 0.40 ms → 0.40 ms | 6121.5 → 6049.5  | 245.5 ms → 256.0 ms | 151.7 MiB → 142.5 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.14 ms → 0.15 ms | 0.18 ms → 0.18 ms | 13170.7 → 9060.6 | 45.4 ms → 49.4 ms   | 71.7 MiB → 72.5 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.22 ms → 0.22 ms | 8597.9 → 8759.0  | 92.2 ms → 96.7 ms   | 116.5 MiB → 116.3 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.05 ms → 1.15 ms | 1.24 ms → 1.53 ms | 1183.6 → 1199.5 | 185.1 ms → 192.6 ms | 141.0 MiB → 141.2 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.36 ms → 1.35 ms | 1.81 ms → 1.79 ms | 939.3 → 933.6   | 281.1 ms → 286.2 ms | 166.9 MiB → 180.1 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.77 ms → 0.78 ms | 0.86 ms → 0.98 ms | 1515.6 → 1368.9 | 50.5 ms → 56.8 ms   | 89.9 MiB → 90.6 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.95 ms → 0.95 ms | 1.37 ms → 1.42 ms | 1110.7 → 1129.0 | 111.3 ms → 113.0 ms | 141.9 MiB → 139.8 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 29.6 ms → 29.6 ms | 30.9 ms → 31.0 ms | 33.8 → 33.5 | 219.1 ms → 228.7 ms | 180.3 MiB → 179.8 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 61.5 ms → 61.3 ms | 62.8 ms → 64.4 ms | 16.4 → 16.4 | 382.0 ms → 393.4 ms | 213.5 MiB → 229.7 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 28.9 ms → 29.2 ms | 30.3 ms → 30.7 ms | 34.4 → 34.2 | 85.6 ms → 88.1 ms   | 116.4 MiB → 121.2 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 64.0 ms → 63.7 ms | 69.5 ms → 68.9 ms | 15.7 → 15.7 | 226.5 ms → 236.2 ms | 175.8 MiB → 177.1 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 71.9 ms → 73.0 ms   | 79.5 ms → 80.2 ms   | 14.0 → 13.9 | 288.7 ms → 299.3 ms | 191.4 MiB → 192.1 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 113.2 ms → 112.2 ms | 118.8 ms → 116.8 ms | 8.76 → 9.06 | 620.8 ms → 531.3 ms | 205.6 MiB → 207.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 76.4 ms → 69.9 ms   | 85.2 ms → 77.9 ms   | 12.7 → 14.1 | 145.1 ms → 157.2 ms | 158.2 MiB → 148.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 103.4 ms → 103.0 ms | 108.1 ms → 107.2 ms | 9.75 → 9.79 | 399.1 ms → 408.1 ms | 162.1 MiB → 160.4 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.60 ms → 1.61 ms | 1.98 ms → 2.10 ms | 634.8 → 651.8 | 199.8 ms → 212.4 ms | 189.4 MiB → 192.9 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.30 ms → 2.33 ms | 3.23 ms → 3.33 ms | 479.4 → 488.6 | 311.4 ms → 323.0 ms | 236.9 MiB → 220.8 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.56 ms → 2.48 ms | 2.34 ms → 2.79 ms | 760.2 → 474.8 | 60.4 ms → 62.7 ms   | 111.8 MiB → 111.0 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.39 ms → 2.40 ms | 3.54 ms → 3.43 ms | 494.4 → 474.9 | 147.1 ms → 144.6 ms | 164.9 MiB → 164.1 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.59 ms → 0.65 ms | 0.72 ms → 0.81 ms | 4332.9 → 3254.3 | 147.4 ms → 152.6 ms | 122.6 MiB → 125.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.77 ms → 0.86 ms | 1.04 ms → 1.15 ms | 2302.3 → 2312.8 | 208.1 ms → 217.4 ms | 147.8 MiB → 144.5 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.40 ms → 0.37 ms | 0.47 ms → 0.46 ms | 3778.2 → 4584.2 | 47.6 ms → 42.6 ms   | 79.0 MiB → 80.4 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.49 ms → 0.53 ms | 0.69 ms → 0.74 ms | 2879.5 → 2655.8 | 83.7 ms → 88.6 ms   | 123.4 MiB → 121.8 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.63 ms → 0.67 ms | 0.86 ms → 0.90 ms | 2862.1 → 2282.7 | 151.1 ms → 161.2 ms | 134.7 MiB → 135.4 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.85 ms → 0.85 ms | 1.16 ms → 1.19 ms | 2008.4 → 2194.5 | 228.1 ms → 258.0 ms | 169.8 MiB → 173.5 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.36 ms → 0.34 ms | 0.42 ms → 0.40 ms | 3749.9 → 4397.0 | 43.5 ms → 43.0 ms   | 87.0 MiB → 86.4 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.47 ms → 0.45 ms | 0.72 ms → 0.71 ms | 3093.6 → 3152.1 | 93.7 ms → 95.0 ms   | 131.5 MiB → 132.7 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 602.0 → 633.8   | 1.97 ms → 1.87 ms | 115.2 MiB → 115.1 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1018.3 → 998.4  | 2.07 ms → 2.09 ms | 116.5 MiB → 115.8 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1278.3 → 1279.5 | 2.49 ms → 2.48 ms | 117.7 MiB → 120.3 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1410.5 → 1419.6 | 2.60 ms → 2.62 ms | 134.3 MiB → 121.8 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1458.7 → 1462.5 | 2.63 ms → 2.63 ms | 126.8 MiB → 127.2 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1245.2 → 1361.6 | 2.37 ms → 2.33 ms | 130.1 MiB → 126.9 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 424.0 → 417.4   | 3.50 ms → 3.54 ms | 188.1 MiB → 194.1 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 706.8 → 702.5   | 3.94 ms → 3.97 ms | 234.4 MiB → 236.1 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 786.0 → 777.5   | 5.07 ms → 5.12 ms | 315.0 MiB → 328.6 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 720.6 → 703.4   | 5.54 ms → 5.65 ms | 478.3 MiB → 520.0 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 663.2 → 627.3   | 6.02 ms → 6.36 ms | 824.4 MiB → 802.1 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1060.1 → 1048.4 | 3.75 ms → 3.79 ms | 344.6 MiB → 365.5 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 612.3 → 629.3   | 2.02 ms → 1.98 ms | 85.1 MiB → 86.6 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1014.9 → 1019.9 | 2.17 ms → 2.17 ms | 89.9 MiB → 90.1 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1265.1 → 1297.6 | 2.60 ms → 2.57 ms | 92.6 MiB → 92.3 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1445.0 → 1437.6 | 2.65 ms → 2.65 ms | 94.9 MiB → 95.8 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 1462.8 → 1437.8 | 2.66 ms → 2.69 ms | 97.5 MiB → 102.4 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1408.2 → 1433.5 | 2.28 ms → 2.27 ms | 107.2 MiB → 104.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 435.4 → 435.6   | 3.72 ms → 3.77 ms | 141.2 MiB → 147.0 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 584.9 → 573.1   | 5.85 ms → 5.92 ms | 203.2 MiB → 206.6 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 499.1 → 515.2   | 7.95 ms → 7.70 ms | 296.7 MiB → 297.6 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 413.7 → 423.5   | 9.54 ms → 9.35 ms | 462.9 MiB → 478.5 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 291.3 → 309.8   | 13.6 ms → 12.7 ms | 753.8 MiB → 752.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 937.2 → 936.0   | 4.23 ms → 4.22 ms | 345.1 MiB → 340.2 MiB |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s        | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | ------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 435.0 → 231.2 | 0.72× → 0.36×   | 2.78 ms → 4.80 ms | +0.81 ms (+41 %) → +2.94 ms (+157 %) | 239.3 MiB → 237.9 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 889.1 → 311.1 | 0.70× → 0.24×   | 3.29 ms → 5.65 ms | +0.80 ms (+32 %) → +3.18 ms (+128 %) | 236.0 MiB → 262.0 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 335.5 → 193.6 | 0.79× → 0.46×   | 4.29 ms → 6.52 ms | +0.80 ms (+23 %) → +2.98 ms (+84 %)  | 296.7 MiB → 311.5 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 613.3 → 369.2 | 0.78× → 0.47×   | 6.43 ms → 10.8 ms | +1.36 ms (+27 %) → +5.67 ms (+111 %) | 424.8 MiB → 451.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 436.0 → 237.2 | 0.71× → 0.38×   | 2.83 ms → 4.79 ms | +0.81 ms (+40 %) → +2.81 ms (+142 %) | 98.4 MiB → 99.9 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 757.8 → 339.1 | 0.60× → 0.26×   | 3.37 ms → 5.59 ms | +0.78 ms (+30 %) → +3.03 ms (+118 %) | 106.3 MiB → 108.6 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 350.9 → 199.3 | 0.81× → 0.46×   | 4.49 ms → 6.66 ms | +0.77 ms (+21 %) → +2.89 ms (+77 %)  | 146.9 MiB → 149.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 412.3 → 268.3 | 0.83× → 0.52×   | 9.62 ms → 14.8 ms | +1.67 ms (+21 %) → +7.06 ms (+92 %)  | 323.1 MiB → 334.9 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1059.9 → 1051.4 | 0.88 ms → 0.89 ms | 1.56 ms → 1.65 ms   | 112.1 MiB → 112.6 MiB |
| Node.js | Native | 4           | 400      | 1954.2 → 1998.2 | 1.90 ms → 1.81 ms | 4.17 ms → 4.38 ms   | 116.1 MiB → 116.4 MiB |
| Node.js | Native | 16          | 400      | 2188.6 → 2240.6 | 6.78 ms → 6.50 ms | 12.9 ms → 11.8 ms   | 117.0 MiB → 117.1 MiB |
| Node.js | Native | 64          | 640      | 1998.0 → 2288.0 | 30.0 ms → 26.2 ms | 54.9 ms → 48.2 ms   | 135.3 MiB → 134.9 MiB |
| Node.js | WASM   | 1           | 400      | 623.2 → 622.8   | 1.25 ms → 1.22 ms | 4.22 ms → 4.10 ms   | 152.0 MiB → 158.7 MiB |
| Node.js | WASM   | 4           | 400      | 610.2 → 621.8   | 5.14 ms → 5.10 ms | 16.2 ms → 16.5 ms   | 155.6 MiB → 157.0 MiB |
| Node.js | WASM   | 16          | 400      | 637.4 → 637.1   | 20.6 ms → 20.2 ms | 65.9 ms → 65.8 ms   | 156.8 MiB → 164.5 MiB |
| Node.js | WASM   | 64          | 640      | 682.2 → 693.5   | 80.2 ms → 78.4 ms | 181.9 ms → 178.7 ms | 197.5 MiB → 176.0 MiB |
| Bun     | Native | 1           | 400      | 925.9 → 963.5   | 0.95 ms → 0.94 ms | 3.05 ms → 2.59 ms   | 85.0 MiB → 85.3 MiB   |
| Bun     | Native | 4           | 400      | 1716.6 → 1684.7 | 2.07 ms → 2.09 ms | 5.45 ms → 4.92 ms   | 87.8 MiB → 91.9 MiB   |
| Bun     | Native | 16          | 400      | 1901.4 → 1981.3 | 8.17 ms → 7.45 ms | 14.1 ms → 16.2 ms   | 91.2 MiB → 92.9 MiB   |
| Bun     | Native | 64          | 640      | 2189.5 → 2222.7 | 27.2 ms → 27.0 ms | 49.8 ms → 47.0 ms   | 107.3 MiB → 103.6 MiB |
| Bun     | WASM   | 1           | 400      | 638.0 → 661.7   | 1.19 ms → 1.19 ms | 4.60 ms → 4.87 ms   | 128.9 MiB → 129.3 MiB |
| Bun     | WASM   | 4           | 400      | 645.6 → 651.6   | 4.91 ms → 4.91 ms | 19.8 ms → 13.1 ms   | 132.3 MiB → 132.6 MiB |
| Bun     | WASM   | 16          | 400      | 635.1 → 658.7   | 22.4 ms → 19.9 ms | 46.0 ms → 45.2 ms   | 131.3 MiB → 137.3 MiB |
| Bun     | WASM   | 64          | 640      | 710.3 → 702.8   | 80.6 ms → 81.4 ms | 173.9 ms → 170.3 ms | 145.0 MiB → 147.7 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1911.9 ms → 1875.7 ms | 1961.9 ms → 1896.7 ms | 0.52 → 0.53 | – → –       | 1.47 GiB → 1.41 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3726.8 ms → 3739.8 ms | 3732.3 ms → 3762.0 ms | 0.27 → 0.27 | – → –       | 1.69 GiB → 1.74 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 2023.5 ms → 1828.7 ms | 2040.6 ms → 1839.1 ms | 0.49 → 0.55 | – → –       | 1.38 GiB → 1.29 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3888.5 ms → 3852.2 ms | 3900.3 ms → 3855.8 ms | 0.26 → 0.26 | – → –       | 1.48 GiB → 1.46 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 168.6 ms → 170.0 ms | 170.9 ms → 177.3 ms | 5.16 → 5.88 | 378.3 ms → 380.2 ms | 314.3 MiB → 295.2 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 243.4 ms → 240.9 ms | 267.3 ms → 251.5 ms | 4.19 → 4.12 | 682.8 ms → 715.5 ms | 293.7 MiB → 274.0 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 168.5 ms → 167.4 ms | 180.4 ms → 177.6 ms | 5.65 → 5.75 | 265.7 ms → 266.9 ms | 270.0 MiB → 251.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 227.4 ms → 230.2 ms | 232.2 ms → 236.0 ms | 4.35 → 4.38 | 507.5 ms → 503.9 ms | 232.2 MiB → 230.3 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.23 ms → 1.99 ms | 4.14 ms → 3.63 ms | 6.97 ms → 6.55 ms | 2352.8 → 2417.9 | 156.8 MiB → 159.9 MiB |
| Node.js | WASM   | 8           | 10.5 ms → 10.2 ms | 20.5 ms → 20.2 ms | 20.6 ms → 20.4 ms | 744.1 → 750.3   | 174.1 MiB → 165.0 MiB |
| Bun     | Native | 8           | 3.34 ms → 2.62 ms | 5.65 ms → 4.65 ms | 8.09 ms → 6.64 ms | 2027.1 → 2314.2 | 95.1 MiB → 95.7 MiB   |
| Bun     | WASM   | 8           | 10.9 ms → 10.1 ms | 18.1 ms → 17.6 ms | 18.2 ms → 18.3 ms | 851.7 → 843.2   | 132.1 MiB → 138.9 MiB |

## README projection

The README table keeps the published v1.3.1 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.1 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.2, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.1 values were themselves projected onto the published v1.3.0 run after the release, so the README of the v1.3.1 tag shows them unprojected. [Published v1.3.1 results](https://github.com/RentnerKev/RentnerPDF/blob/4db0647632de99221cba8f577559dd4ba6962c88/README.md#performance)

| Focus area                                          | Published v1.3.1         | Re-measured v1.3.1       | Factors        | Projected v1.3.2         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1871.1 docs/s, 123.9 MiB | 1245.2 docs/s, 130.1 MiB | ×1.503, ×0.952 | 2046.0 docs/s, 120.8 MiB |
| HTTP invoice server, timer drift p99                | 1.08 ms at 3735.0 PDFs/s | 2.23 ms at 2352.8 PDFs/s | ×0.484, ×1.587 | 0.96 ms at 3838.3 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 254.5 ms, 310.0 MiB      | 168.6 ms, 314.3 MiB      | ×1.509, ×0.986 | 256.7 ms, 291.2 MiB      |
| 100-page text report                                | 29.8 ms, 182.0 MiB       | 29.6 ms, 180.3 MiB       | ×1.007, ×1.009 | 29.8 ms, 181.5 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                               | RAM       | Runtimes                   | v1.3.1 (UTC) | v1.3.2 (UTC) |
| -------------- | ---------------------- | ------------ | ----------------------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S4             | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S13            | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 50801290962 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
