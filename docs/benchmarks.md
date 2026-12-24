# RentnerPDF v1.3.3 vs v1.3.2 benchmarks

Each measurement reads **v1.3.2 → v1.3.3**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.2 (`d4e9c7d`)](https://github.com/RentnerKev/RentnerPDF/commit/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf) · [v1.3.3 (`02ab040`)](https://github.com/RentnerKev/RentnerPDF/commit/02ab040b2408e8092c80a314d3254b8904081969) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/51622609797) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.2 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s           | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ---------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.25 ms → 0.27 ms | 0.45 ms → 0.48 ms | 7020.2 → 7080.4  | 189.3 ms → 190.6 ms | 123.8 MiB → 122.9 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.32 ms → 0.32 ms | 0.39 ms → 0.41 ms | 5611.3 → 5795.3  | 256.6 ms → 257.1 ms | 143.9 MiB → 151.2 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.15 ms → 0.16 ms | 0.18 ms → 0.19 ms | 8733.1 → 10289.3 | 49.1 ms → 48.0 ms   | 73.0 MiB → 73.0 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.22 ms → 0.22 ms | 9204.7 → 8906.7  | 96.1 ms → 98.0 ms   | 113.9 MiB → 113.0 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.05 ms → 1.06 ms | 1.30 ms → 1.30 ms | 1195.0 → 1217.4 | 190.5 ms → 192.2 ms | 141.8 MiB → 141.3 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.34 ms → 1.34 ms | 1.81 ms → 1.86 ms | 934.0 → 926.8   | 294.8 ms → 291.4 ms | 173.2 MiB → 173.1 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.77 ms → 0.78 ms | 0.84 ms → 0.88 ms | 1446.8 → 1481.3 | 53.2 ms → 54.0 ms   | 91.8 MiB → 94.0 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.94 ms → 0.95 ms | 1.27 ms → 1.35 ms | 1156.8 → 1142.1 | 112.9 ms → 114.4 ms | 140.4 MiB → 139.8 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 29.6 ms → 30.1 ms | 31.0 ms → 32.1 ms | 34.1 → 33.6 | 230.1 ms → 229.9 ms | 175.7 MiB → 180.9 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 60.9 ms → 60.9 ms | 63.0 ms → 63.7 ms | 16.5 → 16.5 | 396.4 ms → 396.9 ms | 219.4 MiB → 214.4 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 29.4 ms → 29.5 ms | 30.8 ms → 30.9 ms | 34.0 → 33.8 | 87.7 ms → 88.5 ms   | 122.9 MiB → 122.6 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 63.2 ms → 63.3 ms | 70.6 ms → 68.8 ms | 15.8 → 15.8 | 229.2 ms → 237.1 ms | 176.8 MiB → 176.4 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 111.9 ms → 99.7 ms  | 114.0 ms → 103.5 ms | 9.02 → 10.1 | 395.6 ms → 410.7 ms | 195.4 MiB → 200.0 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 160.2 ms → 160.8 ms | 165.5 ms → 162.6 ms | 6.34 → 6.26 | 674.4 ms → 657.3 ms | 205.0 MiB → 210.9 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 106.7 ms → 95.3 ms  | 111.4 ms → 96.7 ms  | 9.30 → 10.5 | 238.5 ms → 214.5 ms | 158.2 MiB → 148.0 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 145.5 ms → 147.1 ms | 151.1 ms → 149.3 ms | 6.82 → 6.71 | 482.7 ms → 487.5 ms | 159.1 MiB → 162.4 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.58 ms → 1.50 ms | 1.93 ms → 1.86 ms | 634.4 → 712.6 | 207.2 ms → 211.4 ms | 189.0 MiB → 184.7 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.30 ms → 2.22 ms | 3.25 ms → 3.19 ms | 471.1 → 492.9 | 322.7 ms → 315.6 ms | 211.9 MiB → 193.7 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.54 ms → 1.44 ms | 2.45 ms → 1.69 ms | 668.1 → 827.1 | 62.2 ms → 63.6 ms   | 109.3 MiB → 112.1 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.37 ms → 2.12 ms | 3.49 ms → 3.05 ms | 489.2 → 554.4 | 150.4 ms → 147.9 ms | 165.8 MiB → 159.9 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.99 ms → 1.01 ms | 1.13 ms → 1.14 ms | 2018.1 → 1804.6 | 235.9 ms → 241.7 ms | 125.1 MiB → 124.0 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.15 ms → 1.24 ms | 1.61 ms → 1.70 ms | 1255.3 → 1190.4 | 328.2 ms → 333.7 ms | 152.6 MiB → 151.7 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.59 ms → 0.60 ms | 0.71 ms → 0.71 ms | 2162.1 → 2084.3 | 59.2 ms → 58.4 ms   | 78.3 MiB → 78.3 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.84 ms → 0.83 ms | 1.21 ms → 1.22 ms | 1410.2 → 1358.2 | 130.7 ms → 133.3 ms | 123.7 MiB → 121.7 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.94 ms → 1.00 ms | 1.18 ms → 1.19 ms | 1753.6 → 1685.8 | 233.7 ms → 241.1 ms | 135.2 MiB → 135.2 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.17 ms → 1.23 ms | 1.80 ms → 1.83 ms | 1169.8 → 1179.3 | 339.8 ms → 339.6 ms | 170.8 MiB → 170.0 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.59 ms → 0.59 ms | 0.74 ms → 0.68 ms | 2389.1 → 2327.0 | 59.8 ms → 60.3 ms   | 86.6 MiB → 89.0 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.74 ms → 0.90 ms | 1.26 ms → 1.42 ms | 1553.0 → 1494.2 | 141.4 ms → 139.0 ms | 131.5 MiB → 123.7 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 1113.3 → 1107.5 | 1.05 ms → 1.06 ms | 115.5 MiB → 116.3 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1835.5 → 1801.1 | 1.14 ms → 1.16 ms | 117.5 MiB → 116.9 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 2399.4 → 2411.3 | 1.29 ms → 1.30 ms | 119.3 MiB → 119.5 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2775.0 → 2725.4 | 1.32 ms → 1.34 ms | 118.5 MiB → 120.8 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2909.2 → 2761.6 | 1.31 ms → 1.37 ms | 120.0 MiB → 147.6 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 2674.1 → 2647.7 | 1.17 ms → 1.18 ms | 137.8 MiB → 137.8 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 738.4 → 737.8   | 2.03 ms → 2.05 ms | 190.7 MiB → 187.8 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 1244.3 → 1205.1 | 2.21 ms → 2.29 ms | 227.1 MiB → 238.6 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1444.7 → 1436.0 | 2.76 ms → 2.77 ms | 334.3 MiB → 336.4 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1263.2 → 1143.9 | 3.15 ms → 3.48 ms | 536.3 MiB → 532.8 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1245.1 → 1242.0 | 3.20 ms → 3.22 ms | 811.6 MiB → 821.2 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 2110.6 → 2101.6 | 1.88 ms → 1.89 ms | 350.5 MiB → 347.4 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 1093.0 → 1097.6 | 1.14 ms → 1.11 ms | 89.8 MiB → 86.0 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1820.6 → 1811.5 | 1.21 ms → 1.21 ms | 91.2 MiB → 90.3 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 2443.8 → 2406.7 | 1.33 ms → 1.36 ms | 91.8 MiB → 93.0 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 2722.8 → 2714.0 | 1.38 ms → 1.40 ms | 97.3 MiB → 95.5 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2818.0 → 2730.2 | 1.35 ms → 1.38 ms | 100.2 MiB → 98.6 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 2802.4 → 2777.9 | 1.15 ms → 1.16 ms | 106.9 MiB → 107.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 784.4 → 781.8   | 2.18 ms → 2.15 ms | 148.0 MiB → 146.8 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 1030.0 → 998.3  | 3.34 ms → 3.45 ms | 208.9 MiB → 212.8 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 915.4 → 872.9   | 4.31 ms → 4.52 ms | 300.3 MiB → 310.2 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 792.6 → 795.8   | 4.96 ms → 4.94 ms | 483.7 MiB → 491.7 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 516.8 → 448.6   | 7.65 ms → 8.81 ms | 765.3 MiB → 775.8 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1719.1 → 1701.7 | 2.30 ms → 2.33 ms | 353.2 MiB → 357.1 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 2674.1 → 2647.7       | -0.9%  | -2.0% to -0.1% |
| Node.js | CPU per invoice  | 1.17 ms → 1.18 ms     | +1.2%  | +0.5% to +1.9% |
| Node.js | CPU cores in use | 3.13 → 3.13           | 0.0%   | -0.2% to +1.2% |
| Node.js | Peak RSS         | 137.8 MiB → 137.8 MiB | +0.2%  | -2.9% to +6.2% |
| Bun     | Docs/s           | 2802.4 → 2777.9       | -0.7%  | -2.0% to +1.3% |
| Bun     | CPU per invoice  | 1.15 ms → 1.16 ms     | +1.1%  | +0.2% to +1.4% |
| Bun     | CPU cores in use | 3.22 → 3.23           | +0.3%  | -0.8% to +2.7% |
| Bun     | Peak RSS         | 106.9 MiB → 107.5 MiB | +0.2%  | -3.4% to +3.5% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s         | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | -------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 414.6 → 585.7  | 0.37× → 0.53×   | 2.68 ms → 2.01 ms | +1.63 ms (+155 %) → +0.94 ms (+89 %) | 219.7 MiB → 220.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 604.4 → 1263.0 | 0.25× → 0.52×   | 3.02 ms → 2.35 ms | +1.73 ms (+135 %) → +1.05 ms (+81 %) | 262.7 MiB → 251.2 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 343.5 → 464.2  | 0.47× → 0.63×   | 3.68 ms → 3.00 ms | +1.66 ms (+82 %) → +0.95 ms (+47 %)  | 300.2 MiB → 291.3 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 721.8 → 974.9  | 0.50× → 0.68×   | 5.52 ms → 4.08 ms | +2.76 ms (+100 %) → +1.32 ms (+48 %) | 433.5 MiB → 440.8 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 439.7 → 646.2  | 0.40× → 0.59×   | 2.60 ms → 1.88 ms | +1.46 ms (+129 %) → +0.76 ms (+69 %) | 101.0 MiB → 101.1 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 627.5 → 1331.1 | 0.26× → 0.55×   | 3.03 ms → 2.30 ms | +1.69 ms (+127 %) → +0.94 ms (+69 %) | 110.3 MiB → 111.0 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 360.3 → 500.3  | 0.46× → 0.64×   | 3.76 ms → 2.98 ms | +1.58 ms (+73 %) → +0.82 ms (+38 %)  | 151.8 MiB → 156.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 475.5 → 605.8  | 0.52× → 0.69×   | 8.33 ms → 6.51 ms | +4.02 ms (+93 %) → +1.99 ms (+44 %)  | 352.3 MiB → 341.7 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1951.8 → 2031.2 | 0.50 ms → 0.45 ms | 0.82 ms → 0.92 ms   | 112.5 MiB → 113.1 MiB |
| Node.js | Native | 4           | 400      | 3770.6 → 3767.6 | 0.94 ms → 0.96 ms | 2.91 ms → 2.86 ms   | 115.1 MiB → 115.8 MiB |
| Node.js | Native | 16          | 400      | 4305.5 → 4217.6 | 3.49 ms → 3.61 ms | 7.61 ms → 7.87 ms   | 117.5 MiB → 117.4 MiB |
| Node.js | Native | 64          | 640      | 4600.2 → 4572.3 | 12.5 ms → 13.6 ms | 27.8 ms → 26.2 ms   | 133.2 MiB → 135.2 MiB |
| Node.js | WASM   | 1           | 400      | 1181.0 → 1054.3 | 0.71 ms → 0.72 ms | 1.74 ms → 2.63 ms   | 155.1 MiB → 149.4 MiB |
| Node.js | WASM   | 4           | 400      | 1137.1 → 1127.4 | 2.82 ms → 2.97 ms | 15.0 ms → 17.4 ms   | 159.6 MiB → 153.3 MiB |
| Node.js | WASM   | 16          | 400      | 1094.7 → 1105.5 | 12.1 ms → 11.5 ms | 42.7 ms → 34.4 ms   | 156.8 MiB → 162.6 MiB |
| Node.js | WASM   | 64          | 640      | 1233.1 → 1190.9 | 43.5 ms → 44.9 ms | 111.8 ms → 112.8 ms | 167.4 MiB → 176.6 MiB |
| Bun     | Native | 1           | 400      | 1829.2 → 1800.3 | 0.47 ms → 0.49 ms | 1.53 ms → 1.61 ms   | 86.0 MiB → 88.1 MiB   |
| Bun     | Native | 4           | 400      | 3242.8 → 3350.7 | 1.01 ms → 0.98 ms | 4.19 ms → 3.33 ms   | 93.0 MiB → 92.8 MiB   |
| Bun     | Native | 16          | 400      | 3553.8 → 3642.0 | 4.22 ms → 4.03 ms | 9.02 ms → 9.30 ms   | 97.3 MiB → 93.1 MiB   |
| Bun     | Native | 64          | 640      | 4232.7 → 4118.0 | 13.9 ms → 15.5 ms | 26.5 ms → 29.9 ms   | 103.2 MiB → 104.7 MiB |
| Bun     | WASM   | 1           | 400      | 1231.1 → 1191.8 | 0.62 ms → 0.62 ms | 3.24 ms → 2.64 ms   | 142.5 MiB → 141.6 MiB |
| Bun     | WASM   | 4           | 400      | 1208.2 → 1146.6 | 2.78 ms → 3.09 ms | 8.19 ms → 9.85 ms   | 140.2 MiB → 140.5 MiB |
| Bun     | WASM   | 16          | 400      | 1247.1 → 1189.3 | 11.5 ms → 11.6 ms | 30.4 ms → 28.2 ms   | 141.3 MiB → 148.2 MiB |
| Bun     | WASM   | 64          | 640      | 1372.0 → 1304.9 | 41.6 ms → 46.6 ms | 80.7 ms → 92.1 ms   | 150.5 MiB → 145.1 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1891.9 ms → 1923.9 ms | 1922.2 ms → 1959.4 ms | 0.53 → 0.52 | – → –       | 1.42 GiB → 1.41 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3770.7 ms → 3724.3 ms | 3775.9 ms → 3729.2 ms | 0.27 → 0.27 | – → –       | 1.71 GiB → 1.72 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1822.6 ms → 1882.8 ms | 1903.8 ms → 1883.6 ms | 0.55 → 0.53 | – → –       | 1.31 GiB → 1.33 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3921.9 ms → 3847.8 ms | 3934.3 ms → 3854.4 ms | 0.25 → 0.26 | – → –       | 1.49 GiB → 1.51 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 259.9 ms → 257.7 ms | 265.4 ms → 260.4 ms | 3.90 → 3.89 | 557.9 ms → 553.9 ms   | 301.7 MiB → 292.3 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 363.4 ms → 364.6 ms | 367.0 ms → 373.7 ms | 2.75 → 2.71 | 1087.6 ms → 1046.2 ms | 278.6 MiB → 274.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 249.6 ms → 249.6 ms | 254.0 ms → 262.0 ms | 3.91 → 3.93 | 383.4 ms → 394.0 ms   | 252.9 MiB → 268.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 338.1 ms → 337.1 ms | 349.3 ms → 361.5 ms | 3.00 → 2.98 | 768.7 ms → 722.0 ms   | 231.6 MiB → 230.0 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.78 ms → 1.78 ms | 3.13 ms → 3.14 ms | 5.74 ms → 5.79 ms | 2797.0 → 2756.6 | 157.3 MiB → 160.6 MiB |
| Node.js | WASM   | 8           | 9.78 ms → 8.84 ms | 18.0 ms → 18.2 ms | 17.8 ms → 17.9 ms | 859.4 → 854.6   | 181.1 MiB → 174.1 MiB |
| Bun     | Native | 8           | 2.24 ms → 2.20 ms | 3.56 ms → 3.62 ms | 5.70 ms → 5.75 ms | 2685.4 → 2661.9 | 95.6 MiB → 95.4 MiB   |
| Bun     | WASM   | 8           | 8.04 ms → 7.98 ms | 15.0 ms → 14.6 ms | 15.7 ms → 15.9 ms | 984.1 → 971.3   | 138.3 MiB → 138.5 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread         |
| ------- | ---------------- | ----------------- | ------ | -------------- |
| Node.js | Timer drift p99  | 1.78 ms → 1.78 ms | +2.6%  | -7.2% to +6.2% |
| Node.js | PDFs/s           | 2797.0 → 2756.6   | -1.4%  | -4.3% to +1.0% |
| Node.js | CPU per PDF      | 1.19 ms → 1.20 ms | +1.0%  | +0.2% to +1.5% |
| Node.js | CPU cores in use | 3.33 → 3.31       | -0.5%  | -3.0% to +1.6% |
| Bun     | Timer drift p99  | 2.24 ms → 2.20 ms | -1.7%  | -7.5% to +3.8% |
| Bun     | PDFs/s           | 2685.4 → 2661.9   | -0.9%  | -2.7% to -0.3% |
| Bun     | CPU per PDF      | 1.19 ms → 1.20 ms | +0.7%  | +0.3% to +2.0% |
| Bun     | CPU cores in use | 3.20 → 3.19       | -0.1%  | -0.7% to +0.3% |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 154 / 177 ms   | 254 / 267 ms    | 225 / 230 ms     | 183 / 190 ms   |
| 100-page text report                        | 183 / 191 ms   | 348 / 371 ms    | 217 / 236 ms     | 183 / 195 ms   |
| 500-page statement                          | 194 / 211 ms   | 370 / 383 ms    | 241 / 254 ms     | 204 / 211 ms   |
| 100-page text report by pdfmake             | 200 / 210 ms   | 364 / 373 ms    | 243 / 255 ms     | 207 / 226 ms   |
| 1-page invoice, 10 Mbit/s                   | 621 / 625 ms   | 287 / 302 ms    | 787 / 793 ms     | 671 / 674 ms   |
| 100-page text report, 10 Mbit/s             | 750 / 761 ms   | 456 / 471 ms    | 974 / 980 ms     | 858 / 866 ms   |
| 500-page statement, 10 Mbit/s               | 810 / 821 ms   | 1552 / 1570 ms  | 1117 / 1120 ms   | 1002 / 1006 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1180 / 1188 ms | 780 / 802 ms    | 1424 / 1434 ms   | 1318 / 1323 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 550 / 559 ms   | –               | 705 / 710 ms     | 604 / 611 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 745 / 758 ms   | –               | 1035 / 1051 ms   | 936 / 943 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 189 / 195 ms   | 289 / 307 ms    | 261 / 274 ms     | 222 / 225 ms   |
| 500-page statement, 10 Mbit/s, second visit | 449 / 474 ms   | 1545 / 1554 ms  | 581 / 593 ms     | 542 / 558 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.8 / 5.0 ms   | 6.7 / 6.7 ms   |
| 100-page text report, 200%            | 10.8 / 11.0 ms | 9.7 / 9.9 ms   |
| 500-page statement, 100%              | 4.5 / 4.7 ms   | 6.7 / 6.8 ms   |
| 500-page statement, 200%              | 10.5 / 10.6 ms | 9.1 / 9.5 ms   |
| 100-page text report by pdfmake, 100% | 7.4 / 7.5 ms   | 11.2 / 12.0 ms |
| 100-page text report by pdfmake, 200% | 13.8 / 14.0 ms | 14.2 / 14.7 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.2 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.2 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.3, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.2 values were themselves projected onto the published v1.3.1 run. [Published v1.3.2 results](https://github.com/RentnerKev/RentnerPDF/blob/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf/README.md#performance)

| Focus area                                          | Published v1.3.2         | Re-measured v1.3.2       | Factors        | Projected v1.3.3         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1863.3 docs/s, 126.2 MiB | 2674.1 docs/s, 137.8 MiB | ×0.697, ×0.916 | 1846.5 docs/s, 126.4 MiB |
| HTTP invoice server, timer drift p99                | 0.91 ms at 3895.1 PDFs/s | 1.78 ms at 2797.0 PDFs/s | ×0.511, ×1.393 | 0.93 ms at 3839.4 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB      | 259.9 ms, 301.7 MiB      | ×0.970, ×1.080 | 250.0 ms, 315.5 MiB      |
| 100-page text report                                | 30.3 ms, 180.0 MiB       | 29.6 ms, 175.7 MiB       | ×1.022, ×1.024 | 30.7 ms, 185.3 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                               | RAM       | Runtimes                   | v1.3.2 (UTC) | v1.3.3 (UTC) |
| -------------- | ---------------------- | ------------ | ----------------------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S12            | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S13            | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores)               | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 51622609797 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
