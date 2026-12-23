# RentnerPDF v1.3.3 vs v1.3.2 benchmarks

Each measurement reads **v1.3.2 → v1.3.3**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.2 (`d4e9c7d`)](https://github.com/RentnerKev/RentnerPDF/commit/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf) · [v1.3.3 (`09ef08b`)](https://github.com/RentnerKev/RentnerPDF/commit/09ef08b0b76435740a74e2d52a71382342ccf019) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/51371590027) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.2 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.30 ms → 0.30 ms | 0.65 ms → 0.48 ms | 6679.2 → 6630.5   | 197.4 ms → 189.7 ms | 123.8 MiB → 123.6 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.34 ms → 0.36 ms | 0.42 ms → 0.48 ms | 5819.3 → 5945.6   | 262.0 ms → 259.6 ms | 142.2 MiB → 138.0 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.15 ms → 0.15 ms | 0.18 ms → 0.19 ms | 12709.1 → 12486.4 | 48.0 ms → 48.2 ms   | 72.8 MiB → 73.0 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.23 ms → 0.22 ms | 7738.4 → 9168.8   | 96.4 ms → 95.0 ms   | 116.2 MiB → 113.8 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.05 ms → 1.15 ms | 1.29 ms → 1.54 ms | 1172.8 → 1192.4 | 197.0 ms → 198.1 ms | 141.8 MiB → 142.6 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.34 ms → 1.36 ms | 1.87 ms → 1.83 ms | 951.5 → 919.8   | 291.5 ms → 291.9 ms | 170.8 MiB → 171.7 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.76 ms → 0.80 ms | 0.85 ms → 1.00 ms | 1500.4 → 1353.9 | 51.3 ms → 61.0 ms   | 93.0 MiB → 92.1 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.94 ms → 0.94 ms | 1.37 ms → 1.37 ms | 1151.6 → 1095.1 | 114.3 ms → 113.4 ms | 142.5 MiB → 140.4 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 29.1 ms → 29.5 ms | 30.6 ms → 30.5 ms | 33.7 → 34.2 | 230.4 ms → 231.1 ms | 180.7 MiB → 182.2 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 63.2 ms → 62.1 ms | 66.4 ms → 64.5 ms | 16.4 → 16.2 | 387.9 ms → 394.3 ms | 218.4 MiB → 225.0 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 28.9 ms → 29.3 ms | 30.3 ms → 30.9 ms | 34.2 → 33.9 | 88.4 ms → 87.4 ms   | 121.3 MiB → 121.8 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 64.4 ms → 64.2 ms | 68.5 ms → 69.0 ms | 15.9 → 15.6 | 232.3 ms → 235.9 ms | 179.1 MiB → 176.9 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 110.3 ms → 111.9 ms | 112.6 ms → 115.0 ms | 9.13 → 9.13 | 404.7 ms → 398.2 ms | 192.5 MiB → 196.1 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 163.9 ms → 162.3 ms | 168.3 ms → 165.9 ms | 6.20 → 6.19 | 714.6 ms → 692.1 ms | 196.5 MiB → 212.2 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 104.1 ms → 111.7 ms | 108.1 ms → 118.3 ms | 9.19 → 9.36 | 214.8 ms → 208.0 ms | 154.4 MiB → 149.7 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 152.4 ms → 147.9 ms | 204.8 ms → 151.6 ms | 6.61 → 6.71 | 507.7 ms → 500.4 ms | 158.7 MiB → 159.1 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.60 ms → 1.70 ms | 1.91 ms → 2.07 ms | 671.6 → 647.7 | 205.6 ms → 212.2 ms | 191.3 MiB → 193.2 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.35 ms → 2.41 ms | 3.39 ms → 3.37 ms | 482.8 → 477.6 | 324.0 ms → 330.4 ms | 203.5 MiB → 228.0 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 2.48 ms → 1.81 ms | 2.68 ms → 2.65 ms | 623.8 → 564.3 | 61.5 ms → 62.9 ms   | 110.1 MiB → 111.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.24 ms → 2.42 ms | 3.19 ms → 3.55 ms | 512.6 → 481.0 | 147.5 ms → 151.8 ms | 165.3 MiB → 163.4 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.16 ms → 1.15 ms | 1.57 ms → 1.25 ms | 1690.7 → 1750.9 | 284.7 ms → 244.6 ms | 123.2 MiB → 125.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.28 ms → 1.26 ms | 1.77 ms → 1.74 ms | 1200.4 → 1254.3 | 339.0 ms → 339.0 ms | 150.4 MiB → 156.7 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.71 ms → 0.68 ms | 0.80 ms → 0.78 ms | 2096.0 → 2093.7 | 64.5 ms → 63.3 ms   | 78.0 MiB → 78.1 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.93 ms → 0.90 ms | 1.46 ms → 1.35 ms | 1383.5 → 1425.8 | 131.1 ms → 134.4 ms | 118.2 MiB → 118.8 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 1.26 ms → 1.05 ms | 1.58 ms → 1.25 ms | 1489.3 → 1638.7 | 244.7 ms → 240.7 ms | 135.1 MiB → 135.3 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.35 ms → 1.29 ms | 1.93 ms → 1.79 ms | 817.3 → 1173.1  | 347.3 ms → 357.3 ms | 172.4 MiB → 172.0 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.61 ms → 0.63 ms | 0.78 ms → 0.73 ms | 2071.0 → 2021.6 | 76.8 ms → 67.1 ms   | 89.3 MiB → 89.4 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.80 ms → 0.79 ms | 1.33 ms → 1.28 ms | 1522.1 → 1507.4 | 144.7 ms → 143.0 ms | 125.1 MiB → 128.8 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 784.2 → 788.2   | 1.48 ms → 1.44 ms | 115.9 MiB → 114.7 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1315.7 → 1333.1 | 1.57 ms → 1.55 ms | 118.0 MiB → 118.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1727.5 → 1746.1 | 1.79 ms → 1.79 ms | 119.0 MiB → 120.3 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2043.5 → 2011.5 | 1.82 ms → 1.84 ms | 119.8 MiB → 119.1 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2046.9 → 2109.5 | 1.89 ms → 1.84 ms | 144.0 MiB → 120.1 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1860.4 → 1880.9 | 1.68 ms → 1.67 ms | 136.3 MiB → 135.3 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 550.3 → 546.7   | 2.67 ms → 2.75 ms | 192.3 MiB → 182.7 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 941.9 → 930.1   | 2.95 ms → 2.94 ms | 236.6 MiB → 234.1 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1085.0 → 1082.8 | 3.67 ms → 3.68 ms | 318.0 MiB → 318.0 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 989.9 → 1030.6  | 4.03 ms → 3.87 ms | 488.8 MiB → 532.5 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 931.8 → 860.3   | 4.27 ms → 4.64 ms | 817.3 MiB → 910.0 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1553.6 → 1543.8 | 2.56 ms → 2.58 ms | 353.7 MiB → 344.1 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 774.1 → 774.6   | 1.56 ms → 1.57 ms | 87.2 MiB → 88.7 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1301.3 → 1316.8 | 1.66 ms → 1.62 ms | 95.0 MiB → 89.6 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1437.1 → 1777.9 | 1.87 ms → 1.85 ms | 95.0 MiB → 92.8 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1560.1 → 2008.1 | 1.86 ms → 1.87 ms | 95.0 MiB → 92.8 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 1578.0 → 2007.7 | 1.90 ms → 1.91 ms | 98.1 MiB → 100.7 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1712.0 → 1964.9 | 1.66 ms → 1.64 ms | 105.0 MiB → 105.9 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 576.1 → 564.2   | 2.82 ms → 2.88 ms | 145.2 MiB → 145.1 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 785.9 → 783.6   | 4.29 ms → 4.29 ms | 211.1 MiB → 206.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 746.9 → 752.8   | 5.28 ms → 5.22 ms | 306.9 MiB → 309.3 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 615.5 → 696.9   | 6.25 ms → 5.65 ms | 473.2 MiB → 481.4 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 467.8 → 466.9   | 8.38 ms → 8.45 ms | 771.7 MiB → 770.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1350.2 → 1336.9 | 2.94 ms → 2.97 ms | 349.6 MiB → 347.7 MiB |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s         | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | -------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 289.3 → 440.6  | 0.37× → 0.56×   | 3.81 ms → 2.59 ms | +2.32 ms (+157 %) → +1.15 ms (+80 %) | 237.3 MiB → 218.4 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 423.1 → 984.1  | 0.24× → 0.56×   | 4.26 ms → 3.03 ms | +2.47 ms (+138 %) → +1.24 ms (+70 %) | 238.5 MiB → 203.1 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 255.1 → 356.5  | 0.46× → 0.65×   | 4.90 ms → 3.86 ms | +2.23 ms (+84 %) → +1.12 ms (+41 %)  | 265.4 MiB → 308.8 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 554.1 → 772.0  | 0.51× → 0.71×   | 7.18 ms → 5.16 ms | +3.50 ms (+95 %) → +1.48 ms (+40 %)  | 442.3 MiB → 436.8 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 301.0 → 467.2  | 0.39× → 0.60×   | 3.69 ms → 2.53 ms | +2.13 ms (+137 %) → +0.95 ms (+61 %) | 101.5 MiB → 101.0 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 457.2 → 1023.1 | 0.32× → 0.58×   | 4.10 ms → 2.99 ms | +2.23 ms (+119 %) → +1.14 ms (+62 %) | 109.3 MiB → 113.8 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 265.9 → 381.1  | 0.46× → 0.68×   | 5.00 ms → 3.87 ms | +2.18 ms (+77 %) → +0.99 ms (+34 %)  | 150.2 MiB → 154.8 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 396.1 → 536.6  | 0.53× → 0.71×   | 10.0 ms → 7.35 ms | +4.73 ms (+90 %) → +2.13 ms (+41 %)  | 333.9 MiB → 337.4 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1293.4 → 1352.9 | 0.76 ms → 0.69 ms | 1.12 ms → 1.15 ms   | 112.7 MiB → 112.8 MiB |
| Node.js | Native | 4           | 400      | 2733.0 → 2686.7 | 1.33 ms → 1.36 ms | 3.30 ms → 3.77 ms   | 116.3 MiB → 116.5 MiB |
| Node.js | Native | 16          | 400      | 3224.4 → 3218.0 | 4.90 ms → 4.81 ms | 9.90 ms → 10.2 ms   | 118.0 MiB → 116.7 MiB |
| Node.js | Native | 64          | 640      | 3423.4 → 3409.3 | 17.2 ms → 17.6 ms | 33.6 ms → 35.4 ms   | 135.2 MiB → 134.7 MiB |
| Node.js | WASM   | 1           | 400      | 813.9 → 789.3   | 0.97 ms → 0.99 ms | 5.72 ms → 5.78 ms   | 156.1 MiB → 155.8 MiB |
| Node.js | WASM   | 4           | 400      | 869.3 → 807.5   | 3.91 ms → 3.88 ms | 15.3 ms → 18.4 ms   | 149.7 MiB → 159.1 MiB |
| Node.js | WASM   | 16          | 400      | 831.0 → 821.7   | 15.7 ms → 16.0 ms | 43.2 ms → 43.8 ms   | 166.5 MiB → 163.4 MiB |
| Node.js | WASM   | 64          | 640      | 902.1 → 870.0   | 62.8 ms → 63.3 ms | 130.6 ms → 139.4 ms | 175.0 MiB → 176.3 MiB |
| Bun     | Native | 1           | 400      | 1211.1 → 1182.0 | 0.74 ms → 0.75 ms | 2.00 ms → 2.55 ms   | 85.6 MiB → 87.7 MiB   |
| Bun     | Native | 4           | 400      | 2454.2 → 2473.7 | 1.41 ms → 1.40 ms | 4.17 ms → 3.84 ms   | 89.8 MiB → 89.8 MiB   |
| Bun     | Native | 16          | 400      | 2735.3 → 2719.1 | 5.44 ms → 5.61 ms | 11.8 ms → 10.1 ms   | 94.6 MiB → 96.5 MiB   |
| Bun     | Native | 64          | 640      | 3218.8 → 3186.9 | 20.0 ms → 18.2 ms | 34.0 ms → 35.4 ms   | 104.6 MiB → 104.3 MiB |
| Bun     | WASM   | 1           | 400      | 896.5 → 855.8   | 0.91 ms → 0.92 ms | 3.88 ms → 4.57 ms   | 136.8 MiB → 138.7 MiB |
| Bun     | WASM   | 4           | 400      | 853.6 → 901.4   | 4.18 ms → 3.69 ms | 9.63 ms → 9.76 ms   | 135.6 MiB → 137.8 MiB |
| Bun     | WASM   | 16          | 400      | 859.1 → 894.7   | 16.3 ms → 15.3 ms | 32.0 ms → 32.7 ms   | 136.6 MiB → 144.7 MiB |
| Bun     | WASM   | 64          | 640      | 920.1 → 964.3   | 65.6 ms → 62.2 ms | 110.8 ms → 110.4 ms | 156.5 MiB → 147.4 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1884.9 ms → 1889.6 ms | 2051.0 ms → 1907.2 ms | 0.53 → 0.53 | – → –       | 1.51 GiB → 1.47 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3723.5 ms → 3725.4 ms | 3723.9 ms → 3738.2 ms | 0.27 → 0.27 | – → –       | 1.71 GiB → 1.73 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 2118.1 ms → 1827.0 ms | 2148.0 ms → 1827.9 ms | 0.47 → 0.55 | – → –       | 1.37 GiB → 1.33 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3793.7 ms → 3807.6 ms | 3801.8 ms → 3824.5 ms | 0.26 → 0.26 | – → –       | 1.41 GiB → 1.54 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 185.2 ms → 189.9 ms | 210.6 ms → 237.9 ms | 5.26 → 5.36 | 412.3 ms → 405.9 ms | 309.1 MiB → 295.2 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 258.7 ms → 255.2 ms | 293.2 ms → 288.8 ms | 3.92 → 3.81 | 769.5 ms → 741.7 ms | 274.5 MiB → 273.4 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 183.2 ms → 184.7 ms | 190.2 ms → 192.2 ms | 5.28 → 5.39 | 282.2 ms → 299.9 ms | 267.2 MiB → 265.0 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 253.9 ms → 238.3 ms | 267.9 ms → 242.5 ms | 4.05 → 4.03 | 547.5 ms → 536.6 ms | 233.1 MiB → 230.9 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.53 ms → 1.64 ms | 3.15 ms → 3.05 ms | 5.56 ms → 5.49 ms | 3083.0 → 3077.4 | 158.4 MiB → 155.6 MiB |
| Node.js | WASM   | 8           | 8.60 ms → 7.92 ms | 16.8 ms → 14.4 ms | 15.3 ms → 15.5 ms | 991.0 → 984.5   | 166.2 MiB → 175.8 MiB |
| Bun     | Native | 8           | 2.87 ms → 2.85 ms | 4.52 ms → 4.00 ms | 6.62 ms → 5.85 ms | 2459.3 → 2620.3 | 98.4 MiB → 96.1 MiB   |
| Bun     | WASM   | 8           | 7.64 ms → 8.20 ms | 12.5 ms → 13.8 ms | 13.7 ms → 13.6 ms | 1129.1 → 1130.2 | 136.9 MiB → 139.1 MiB |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 147 / 168 ms   | 224 / 254 ms    | 213 / 226 ms     | 173 / 185 ms   |
| 100-page text report                        | 173 / 191 ms   | 328 / 345 ms    | 209 / 227 ms     | 180 / 187 ms   |
| 500-page statement                          | 193 / 203 ms   | 345 / 367 ms    | 226 / 238 ms     | 190 / 200 ms   |
| 100-page text report by pdfmake             | 201 / 206 ms   | 343 / 355 ms    | 237 / 242 ms     | 202 / 212 ms   |
| 1-page invoice, 10 Mbit/s                   | 619 / 624 ms   | 285 / 290 ms    | 787 / 800 ms     | 672 / 677 ms   |
| 100-page text report, 10 Mbit/s             | 742 / 755 ms   | 456 / 461 ms    | 973 / 976 ms     | 859 / 863 ms   |
| 500-page statement, 10 Mbit/s               | 822 / 826 ms   | 1549 / 1560 ms  | 1115 / 1128 ms   | 1001 / 1005 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1174 / 1185 ms | 781 / 802 ms    | 1426 / 1432 ms   | 1313 / 1329 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 554 / 555 ms   | –               | 706 / 726 ms     | 608 / 610 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 753 / 758 ms   | –               | 1037 / 1041 ms   | 938 / 943 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 190 / 197 ms   | 300 / 309 ms    | 256 / 268 ms     | 221 / 236 ms   |
| 500-page statement, 10 Mbit/s, second visit | 461 / 476 ms   | 1554 / 1572 ms  | 575 / 594 ms     | 548 / 558 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.8 / 5.0 ms   | 6.6 / 6.7 ms   |
| 100-page text report, 200%            | 10.7 / 10.8 ms | 9.8 / 10.0 ms  |
| 500-page statement, 100%              | 4.5 / 4.7 ms   | 6.7 / 6.9 ms   |
| 500-page statement, 200%              | 10.5 / 10.6 ms | 9.4 / 9.6 ms   |
| 100-page text report by pdfmake, 100% | 7.5 / 7.8 ms   | 11.3 / 11.8 ms |
| 100-page text report by pdfmake, 200% | 13.8 / 14.1 ms | 14.1 / 14.7 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.2 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.2 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.3, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.2 values were themselves projected onto the published v1.3.1 run. [Published v1.3.2 results](https://github.com/RentnerKev/RentnerPDF/blob/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf/README.md#performance)

| Focus area                                          | Published v1.3.2         | Re-measured v1.3.2       | Factors        | Projected v1.3.3         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1863.3 docs/s, 126.2 MiB | 1860.4 docs/s, 136.3 MiB | ×1.002, ×0.926 | 1883.8 docs/s, 125.3 MiB |
| HTTP invoice server, timer drift p99                | 0.91 ms at 3895.1 PDFs/s | 1.53 ms at 3083.0 PDFs/s | ×0.595, ×1.263 | 0.97 ms at 3888.0 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB      | 185.2 ms, 309.1 MiB      | ×1.361, ×1.054 | 258.6 ms, 311.0 MiB      |
| 100-page text report                                | 30.3 ms, 180.0 MiB       | 29.1 ms, 180.7 MiB       | ×1.040, ×0.996 | 30.7 ms, 181.4 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                               | RAM       | Runtimes                   | v1.3.2 (UTC) | v1.3.3 (UTC) |
| -------------- | ---------------------- | ------------ | ----------------------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)                      | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 51371590027 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
