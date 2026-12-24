# RentnerPDF v1.3.3 vs v1.3.2 benchmarks

Each measurement reads **v1.3.2 → v1.3.3**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.2 (`d4e9c7d`)](https://github.com/RentnerKev/RentnerPDF/commit/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf) · [v1.3.3 (`4d1e790`)](https://github.com/RentnerKev/RentnerPDF/commit/4d1e7901f576333ad6146fd3b0bb5c248b37d8cb) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/51595030722) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.2 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.30 ms → 0.34 ms | 0.49 ms → 0.51 ms | 7412.7 → 8532.0   | 194.0 ms → 193.9 ms | 122.7 MiB → 122.3 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.45 ms → 0.38 ms | 0.56 ms → 0.50 ms | 5770.8 → 5742.9   | 262.8 ms → 261.6 ms | 149.7 MiB → 149.0 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.16 ms → 0.15 ms | 0.20 ms → 0.18 ms | 12895.6 → 12678.8 | 49.4 ms → 49.1 ms   | 72.8 MiB → 72.7 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.24 ms → 0.25 ms | 7744.7 → 8810.0   | 97.5 ms → 98.0 ms   | 115.8 MiB → 110.9 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.36 ms → 1.23 ms | 1.61 ms → 1.42 ms | 1168.2 → 1181.7 | 206.6 ms → 197.1 ms | 141.9 MiB → 142.2 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.64 ms → 1.62 ms | 2.37 ms → 2.22 ms | 934.5 → 904.9   | 305.5 ms → 310.2 ms | 182.0 MiB → 173.3 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.96 ms → 0.80 ms | 1.18 ms → 0.98 ms | 1426.7 → 1426.7 | 55.6 ms → 53.3 ms   | 91.2 MiB → 94.5 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 1.11 ms → 1.01 ms | 1.76 ms → 1.42 ms | 1108.3 → 1124.7 | 119.7 ms → 118.5 ms | 134.5 MiB → 131.8 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 30.5 ms → 30.7 ms | 31.6 ms → 31.8 ms | 33.3 → 32.0 | 229.6 ms → 239.7 ms | 178.6 MiB → 181.7 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 61.6 ms → 62.3 ms | 64.4 ms → 64.8 ms | 16.3 → 16.1 | 402.6 ms → 396.8 ms | 220.6 MiB → 221.4 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 31.5 ms → 31.0 ms | 32.3 ms → 32.8 ms | 31.6 → 32.2 | 89.5 ms → 92.6 ms   | 117.9 MiB → 120.3 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 63.6 ms → 65.2 ms | 72.4 ms → 71.7 ms | 15.7 → 15.5 | 233.1 ms → 237.8 ms | 179.4 MiB → 177.6 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 89.7 ms → 83.0 ms   | 93.3 ms → 86.7 ms   | 11.2 → 12.1 | 295.0 ms → 294.0 ms | 198.2 MiB → 197.1 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 115.2 ms → 114.5 ms | 120.7 ms → 121.4 ms | 8.77 → 8.92 | 493.5 ms → 482.9 ms | 217.5 MiB → 206.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 87.4 ms → 77.4 ms   | 89.1 ms → 88.5 ms   | 11.5 → 12.9 | 157.9 ms → 158.3 ms | 154.7 MiB → 149.3 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 112.4 ms → 109.0 ms | 114.2 ms → 116.1 ms | 8.93 → 9.41 | 356.2 ms → 343.6 ms | 160.7 MiB → 163.8 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.71 ms → 1.65 ms | 1.92 ms → 2.08 ms | 650.1 → 688.7 | 207.4 ms → 213.1 ms | 189.9 MiB → 191.4 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.44 ms → 2.44 ms | 3.27 ms → 3.40 ms | 475.6 → 489.2 | 333.2 ms → 328.8 ms | 232.0 MiB → 217.7 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.68 ms → 1.58 ms | 2.85 ms → 1.82 ms | 500.7 → 810.4 | 63.4 ms → 65.8 ms   | 110.3 MiB → 110.5 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.44 ms → 2.35 ms | 3.68 ms → 3.48 ms | 485.3 → 495.9 | 149.1 ms → 148.4 ms | 164.3 MiB → 161.9 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.89 ms → 0.93 ms | 1.07 ms → 1.09 ms | 2612.6 → 2791.2 | 206.3 ms → 206.5 ms | 125.5 MiB → 125.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.06 ms → 0.98 ms | 1.49 ms → 1.40 ms | 1652.9 → 1657.2 | 286.1 ms → 297.4 ms | 158.3 MiB → 147.3 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.54 ms → 0.53 ms | 0.62 ms → 0.59 ms | 3151.5 → 2633.4 | 58.0 ms → 57.7 ms   | 78.9 MiB → 86.3 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.74 ms → 0.71 ms | 1.04 ms → 0.96 ms | 2028.5 → 2019.5 | 116.5 ms → 114.9 ms | 123.9 MiB → 120.1 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.81 ms → 0.82 ms | 1.05 ms → 1.06 ms | 2145.1 → 1995.4 | 208.1 ms → 209.1 ms | 135.3 MiB → 135.3 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.01 ms → 0.98 ms | 1.43 ms → 1.42 ms | 1610.6 → 1545.5 | 294.7 ms → 309.5 ms | 165.4 MiB → 160.7 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.50 ms → 0.53 ms | 0.58 ms → 0.62 ms | 3124.3 → 3085.9 | 58.9 ms → 57.9 ms   | 88.3 MiB → 86.9 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.65 ms → 0.64 ms | 0.99 ms → 0.92 ms | 2299.8 → 2241.9 | 123.3 ms → 122.3 ms | 131.7 MiB → 133.7 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 787.9 → 782.8   | 1.49 ms → 1.50 ms | 115.7 MiB → 114.9 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1354.6 → 1314.9 | 1.52 ms → 1.58 ms | 118.0 MiB → 117.9 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1775.2 → 1769.5 | 1.74 ms → 1.75 ms | 120.5 MiB → 120.7 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2079.8 → 2052.4 | 1.76 ms → 1.79 ms | 120.0 MiB → 119.9 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2179.1 → 2151.5 | 1.78 ms → 1.78 ms | 120.7 MiB → 119.0 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1893.8 → 1900.6 | 1.63 ms → 1.63 ms | 136.8 MiB → 135.7 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 570.6 → 555.7   | 2.61 ms → 2.73 ms | 198.0 MiB → 190.6 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 974.9 → 976.6   | 2.86 ms → 2.86 ms | 240.3 MiB → 229.0 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1126.3 → 1144.8 | 3.54 ms → 3.48 ms | 314.2 MiB → 338.6 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1047.1 → 961.8  | 3.78 ms → 4.15 ms | 503.2 MiB → 530.2 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 870.2 → 980.6   | 4.59 ms → 4.07 ms | 853.4 MiB → 805.8 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1618.9 → 1605.3 | 2.46 ms → 2.48 ms | 338.2 MiB → 334.4 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 752.1 → 794.5   | 1.62 ms → 1.55 ms | 85.8 MiB → 88.1 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1238.6 → 1244.9 | 1.75 ms → 1.71 ms | 90.6 MiB → 92.5 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1745.6 → 1807.5 | 1.84 ms → 1.78 ms | 95.0 MiB → 93.1 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1989.8 → 1973.3 | 1.84 ms → 1.87 ms | 96.0 MiB → 95.9 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2039.5 → 2023.5 | 1.88 ms → 1.90 ms | 101.0 MiB → 98.5 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1955.5 → 1933.0 | 1.61 ms → 1.62 ms | 107.1 MiB → 107.1 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 595.2 → 567.9   | 2.80 ms → 2.91 ms | 148.2 MiB → 145.0 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 790.6 → 788.8   | 4.26 ms → 4.36 ms | 206.3 MiB → 210.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 758.5 → 734.6   | 5.21 ms → 5.38 ms | 305.5 MiB → 310.7 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 663.1 → 675.4   | 5.95 ms → 5.84 ms | 482.9 MiB → 480.4 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 403.8 → 400.1   | 9.81 ms → 9.89 ms | 770.7 MiB → 772.7 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1344.9 → 1282.5 | 2.94 ms → 3.10 ms | 347.3 MiB → 347.0 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread          |
| ------- | ---------------- | --------------------- | ------ | --------------- |
| Node.js | Docs/s           | 1893.8 → 1900.6       | +0.2%  | -7.1% to +8.3%  |
| Node.js | CPU per invoice  | 1.63 ms → 1.63 ms     | +0.2%  | -8.1% to +8.7%  |
| Node.js | CPU cores in use | 3.10 → 3.11           | +0.3%  | -0.4% to +1.3%  |
| Node.js | Peak RSS         | 136.8 MiB → 135.7 MiB | -0.7%  | -4.5% to +5.2%  |
| Bun     | Docs/s           | 1955.5 → 1933.0       | -0.1%  | -9.1% to +6.9%  |
| Bun     | CPU per invoice  | 1.61 ms → 1.62 ms     | +0.1%  | -7.4% to +11.8% |
| Bun     | CPU cores in use | 3.15 → 3.16           | +0.2%  | -1.3% to +1.6%  |
| Bun     | Peak RSS         | 107.1 MiB → 107.1 MiB | +0.5%  | -3.3% to +2.5%  |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s         | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | -------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 304.4 → 424.4  | 0.39× → 0.54×   | 3.67 ms → 2.77 ms | +2.18 ms (+146 %) → +1.27 ms (+84 %) | 239.0 MiB → 218.9 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 435.9 → 985.5  | 0.25× → 0.56×   | 4.06 ms → 2.98 ms | +2.32 ms (+133 %) → +1.23 ms (+71 %) | 220.8 MiB → 229.6 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 252.5 → 364.7  | 0.44× → 0.66×   | 4.99 ms → 3.82 ms | +2.38 ms (+91 %) → +1.10 ms (+40 %)  | 301.0 MiB → 308.2 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 563.1 → 748.6  | 0.50× → 0.65×   | 7.03 ms → 5.32 ms | +3.49 ms (+99 %) → +1.84 ms (+53 %)  | 433.7 MiB → 437.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 312.8 → 477.6  | 0.42× → 0.60×   | 3.63 ms → 2.53 ms | +2.01 ms (+125 %) → +0.98 ms (+63 %) | 99.6 MiB → 102.0 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 452.0 → 1012.8 | 0.26× → 0.56×   | 4.03 ms → 2.97 ms | +2.19 ms (+119 %) → +1.19 ms (+66 %) | 109.7 MiB → 111.2 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 265.5 → 387.1  | 0.45× → 0.68×   | 5.06 ms → 3.88 ms | +2.26 ms (+81 %) → +0.97 ms (+33 %)  | 152.4 MiB → 155.4 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 379.2 → 502.8  | 0.50× → 0.68×   | 10.5 ms → 7.88 ms | +5.26 ms (+101 %) → +2.50 ms (+46 %) | 354.1 MiB → 339.3 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1389.7 → 1356.1 | 0.67 ms → 0.69 ms | 1.11 ms → 1.46 ms   | 111.5 MiB → 112.4 MiB |
| Node.js | Native | 4           | 400      | 2762.7 → 2737.5 | 1.31 ms → 1.35 ms | 3.04 ms → 2.85 ms   | 116.1 MiB → 116.0 MiB |
| Node.js | Native | 16          | 400      | 3284.4 → 3261.6 | 4.31 ms → 4.59 ms | 9.65 ms → 9.24 ms   | 116.1 MiB → 115.9 MiB |
| Node.js | Native | 64          | 640      | 3465.3 → 3464.9 | 17.0 ms → 17.3 ms | 35.2 ms → 35.7 ms   | 134.4 MiB → 135.0 MiB |
| Node.js | WASM   | 1           | 400      | 854.0 → 805.2   | 0.96 ms → 0.98 ms | 2.68 ms → 5.53 ms   | 159.2 MiB → 155.6 MiB |
| Node.js | WASM   | 4           | 400      | 845.8 → 808.1   | 3.85 ms → 3.97 ms | 14.4 ms → 19.2 ms   | 159.5 MiB → 153.2 MiB |
| Node.js | WASM   | 16          | 400      | 839.1 → 860.8   | 16.4 ms → 15.7 ms | 64.1 ms → 64.2 ms   | 159.5 MiB → 163.9 MiB |
| Node.js | WASM   | 64          | 640      | 934.2 → 899.5   | 60.5 ms → 60.7 ms | 115.9 ms → 134.3 ms | 175.3 MiB → 174.9 MiB |
| Bun     | Native | 1           | 400      | 1201.1 → 1188.2 | 0.74 ms → 0.75 ms | 2.19 ms → 1.73 ms   | 87.3 MiB → 85.6 MiB   |
| Bun     | Native | 4           | 400      | 2395.9 → 2328.6 | 1.45 ms → 1.48 ms | 3.80 ms → 4.43 ms   | 92.0 MiB → 92.3 MiB   |
| Bun     | Native | 16          | 400      | 2739.8 → 2712.2 | 5.53 ms → 5.47 ms | 11.0 ms → 11.3 ms   | 95.2 MiB → 95.1 MiB   |
| Bun     | Native | 64          | 640      | 3250.3 → 3243.5 | 18.5 ms → 16.8 ms | 33.1 ms → 34.0 ms   | 105.4 MiB → 103.7 MiB |
| Bun     | WASM   | 1           | 400      | 869.5 → 832.3   | 0.91 ms → 1.03 ms | 3.82 ms → 3.54 ms   | 136.3 MiB → 139.7 MiB |
| Bun     | WASM   | 4           | 400      | 881.3 → 865.3   | 3.75 ms → 4.09 ms | 11.7 ms → 9.81 ms   | 136.3 MiB → 139.4 MiB |
| Bun     | WASM   | 16          | 400      | 903.2 → 873.4   | 15.2 ms → 16.4 ms | 34.9 ms → 38.2 ms   | 141.7 MiB → 146.0 MiB |
| Bun     | WASM   | 64          | 640      | 998.0 → 966.2   | 54.8 ms → 58.7 ms | 111.1 ms → 115.6 ms | 144.2 MiB → 147.4 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1866.3 ms → 1895.3 ms | 1909.4 ms → 1915.1 ms | 0.54 → 0.53 | – → –       | 1.41 GiB → 1.51 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3803.5 ms → 3783.5 ms | 3816.3 ms → 3784.5 ms | 0.26 → 0.26 | – → –       | 1.75 GiB → 1.78 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1853.3 ms → 1863.9 ms | 1863.5 ms → 1886.0 ms | 0.54 → 0.54 | – → –       | 1.30 GiB → 1.32 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3814.8 ms → 4270.7 ms | 3827.6 ms → 4270.7 ms | 0.26 → 0.23 | – → –       | 1.43 GiB → 1.48 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 279.4 ms → 281.9 ms | 285.6 ms → 290.7 ms | 3.57 → 3.59 | 589.6 ms → 587.0 ms   | 295.9 MiB → 295.5 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 382.5 ms → 386.3 ms | 384.4 ms → 390.1 ms | 2.58 → 2.59 | 1129.8 ms → 1099.0 ms | 270.4 MiB → 271.9 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 272.7 ms → 277.3 ms | 283.0 ms → 283.3 ms | 3.71 → 3.61 | 433.8 ms → 425.6 ms   | 253.7 MiB → 246.2 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 356.5 ms → 360.4 ms | 362.5 ms → 375.7 ms | 2.81 → 2.79 | 796.6 ms → 755.8 ms   | 231.3 MiB → 242.2 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.03 ms → 2.14 ms | 3.79 ms → 3.87 ms | 6.66 ms → 6.80 ms | 2315.2 → 2287.4 | 157.2 MiB → 155.6 MiB |
| Node.js | WASM   | 8           | 9.78 ms → 9.72 ms | 18.8 ms → 19.0 ms | 19.6 ms → 19.6 ms | 777.6 → 777.3   | 176.9 MiB → 165.1 MiB |
| Bun     | Native | 8           | 3.60 ms → 3.69 ms | 5.44 ms → 5.78 ms | 7.37 ms → 7.55 ms | 2025.6 → 1990.6 | 94.7 MiB → 94.9 MiB   |
| Bun     | WASM   | 8           | 9.47 ms → 9.07 ms | 17.3 ms → 16.8 ms | 17.2 ms → 17.4 ms | 892.6 → 881.9   | 136.4 MiB → 135.5 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread          |
| ------- | ---------------- | ----------------- | ------ | --------------- |
| Node.js | Timer drift p99  | 2.03 ms → 2.14 ms | +6.7%  | -6.0% to +15.2% |
| Node.js | PDFs/s           | 2315.2 → 2287.4   | -1.4%  | -4.9% to +2.2%  |
| Node.js | CPU per PDF      | 1.44 ms → 1.46 ms | +0.9%  | +0.7% to +1.4%  |
| Node.js | CPU cores in use | 3.34 → 3.32       | -0.7%  | -4.0% to +2.9%  |
| Bun     | Timer drift p99  | 3.60 ms → 3.69 ms | +2.1%  | -4.2% to +6.7%  |
| Bun     | PDFs/s           | 2025.6 → 1990.6   | -1.4%  | -4.0% to -0.3%  |
| Bun     | CPU per PDF      | 1.49 ms → 1.50 ms | +0.7%  | +0.1% to +1.3%  |
| Bun     | CPU cores in use | 3.01 → 2.99       | -0.6%  | -3.4% to +0.3%  |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 205 / 244 ms   | 345 / 363 ms    | 307 / 320 ms     | 244 / 254 ms   |
| 100-page text report                        | 240 / 268 ms   | 452 / 466 ms    | 302 / 325 ms     | 251 / 265 ms   |
| 500-page statement                          | 254 / 274 ms   | 471 / 488 ms    | 329 / 352 ms     | 262 / 276 ms   |
| 100-page text report by pdfmake             | 265 / 280 ms   | 458 / 477 ms    | 332 / 353 ms     | 296 / 310 ms   |
| 1-page invoice, 10 Mbit/s                   | 636 / 641 ms   | 372 / 391 ms    | 833 / 855 ms     | 709 / 720 ms   |
| 100-page text report, 10 Mbit/s             | 776 / 786 ms   | 493 / 503 ms    | 1027 / 1041 ms   | 903 / 915 ms   |
| 500-page statement, 10 Mbit/s               | 842 / 856 ms   | 1562 / 1582 ms  | 1166 / 1188 ms   | 1045 / 1054 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1205 / 1220 ms | 808 / 820 ms    | 1484 / 1496 ms   | 1369 / 1388 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 565 / 572 ms   | –               | 737 / 753 ms     | 634 / 638 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 786 / 811 ms   | –               | 1070 / 1104 ms   | 969 / 985 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 218 / 239 ms   | 373 / 402 ms    | 319 / 343 ms     | 279 / 295 ms   |
| 500-page statement, 10 Mbit/s, second visit | 508 / 519 ms   | 1580 / 1593 ms  | 653 / 684 ms     | 594 / 611 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 6.6 / 7.0 ms   | 8.7 / 8.8 ms   |
| 100-page text report, 200%            | 14.2 / 14.6 ms | 12.5 / 12.9 ms |
| 500-page statement, 100%              | 6.0 / 6.2 ms   | 8.9 / 9.4 ms   |
| 500-page statement, 200%              | 13.6 / 13.8 ms | 11.8 / 12.1 ms |
| 100-page text report by pdfmake, 100% | 10.1 / 10.4 ms | 15.1 / 17.0 ms |
| 100-page text report by pdfmake, 200% | 17.7 / 18.1 ms | 19.0 / 20.4 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.2 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.2 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.3, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.2 values were themselves projected onto the published v1.3.1 run. [Published v1.3.2 results](https://github.com/RentnerKev/RentnerPDF/blob/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf/README.md#performance)

| Focus area                                          | Published v1.3.2         | Re-measured v1.3.2       | Factors        | Projected v1.3.3         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1863.3 docs/s, 126.2 MiB | 1893.8 docs/s, 136.8 MiB | ×0.984, ×0.923 | 1866.3 docs/s, 125.3 MiB |
| HTTP invoice server, timer drift p99                | 0.91 ms at 3895.1 PDFs/s | 2.03 ms at 2315.2 PDFs/s | ×0.447, ×1.682 | 0.97 ms at 3839.1 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB      | 279.4 ms, 295.9 MiB      | ×0.902, ×1.101 | 254.3 ms, 325.3 MiB      |
| 100-page text report                                | 30.3 ms, 180.0 MiB       | 30.5 ms, 178.6 MiB       | ×0.991, ×1.008 | 30.5 ms, 183.1 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.2 (UTC) | v1.3.3 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S4             | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6973P-C (4 available cores)        | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S12            | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 51595030722 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
