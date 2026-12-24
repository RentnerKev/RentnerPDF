# RentnerPDF v1.3.3 vs v1.3.2 benchmarks

Each measurement reads **v1.3.2 → v1.3.3**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.2 (`d4e9c7d`)](https://github.com/RentnerKev/RentnerPDF/commit/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf) · [v1.3.3 (`ae6bddd`)](https://github.com/RentnerKev/RentnerPDF/commit/ae6bddddf62a1dea5b7cb5ae7e2980cc5f8b471d) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/51473828001) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.2 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.28 ms → 0.28 ms | 0.45 ms → 0.46 ms | 7245.8 → 8345.6   | 192.0 ms → 190.8 ms | 122.4 MiB → 124.1 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.33 ms → 0.32 ms | 0.45 ms → 0.39 ms | 5917.3 → 5933.9   | 256.5 ms → 257.9 ms | 142.8 MiB → 146.0 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.15 ms → 0.15 ms | 0.18 ms → 0.19 ms | 12651.7 → 12004.6 | 49.2 ms → 48.8 ms   | 72.9 MiB → 72.4 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.22 ms → 0.23 ms | 8819.2 → 7643.4   | 96.5 ms → 95.3 ms   | 117.3 MiB → 116.0 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.06 ms → 1.09 ms | 1.23 ms → 1.37 ms | 1188.8 → 1194.6 | 193.6 ms → 195.6 ms | 140.1 MiB → 141.3 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.33 ms → 1.38 ms | 1.83 ms → 1.85 ms | 942.8 → 921.4   | 293.4 ms → 292.5 ms | 176.8 MiB → 182.1 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.77 ms → 0.77 ms | 0.87 ms → 0.87 ms | 1476.2 → 1427.6 | 53.5 ms → 52.6 ms   | 90.3 MiB → 91.5 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.94 ms → 0.95 ms | 1.28 ms → 1.41 ms | 1119.8 → 1160.5 | 113.6 ms → 114.6 ms | 141.5 MiB → 139.4 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 29.5 ms → 29.6 ms | 30.6 ms → 34.1 ms | 33.5 → 33.9 | 231.1 ms → 231.8 ms | 179.9 MiB → 180.6 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 60.7 ms → 60.8 ms | 64.3 ms → 62.7 ms | 16.6 → 16.6 | 387.5 ms → 396.4 ms | 225.6 MiB → 215.5 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 29.6 ms → 29.3 ms | 31.9 ms → 31.2 ms | 33.0 → 34.2 | 88.3 ms → 88.9 ms   | 117.5 MiB → 122.5 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 63.4 ms → 63.4 ms | 70.4 ms → 69.4 ms | 15.7 → 15.8 | 229.7 ms → 234.2 ms | 177.3 MiB → 177.5 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 101.9 ms → 104.0 ms | 104.4 ms → 107.1 ms | 10.2 → 9.94 | 360.4 ms → 377.7 ms | 194.9 MiB → 191.0 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 148.3 ms → 147.6 ms | 155.9 ms → 152.2 ms | 6.82 → 6.81 | 658.7 ms → 669.4 ms | 205.6 MiB → 207.1 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 98.1 ms → 98.5 ms   | 102.6 ms → 101.5 ms | 10.3 → 10.4 | 196.1 ms → 197.5 ms | 155.1 MiB → 144.9 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 134.9 ms → 134.6 ms | 137.3 ms → 139.3 ms | 7.52 → 7.45 | 482.0 ms → 486.8 ms | 159.8 MiB → 160.9 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.67 ms → 1.58 ms | 2.06 ms → 2.00 ms | 653.3 → 673.6 | 207.9 ms → 208.7 ms | 190.4 MiB → 189.3 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.38 ms → 2.50 ms | 3.35 ms → 3.48 ms | 484.1 → 479.5 | 329.7 ms → 320.8 ms | 218.4 MiB → 240.2 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 2.46 ms → 2.49 ms | 2.65 ms → 2.80 ms | 622.7 → 452.5 | 64.2 ms → 65.3 ms   | 112.1 MiB → 109.3 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.20 ms → 2.23 ms | 3.11 ms → 3.15 ms | 521.9 → 539.3 | 148.6 ms → 148.6 ms | 163.0 MiB → 165.1 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.76 ms → 0.76 ms | 0.80 ms → 0.81 ms | 2225.4 → 2545.6 | 189.5 ms → 191.1 ms | 123.7 MiB → 125.0 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.81 ms → 0.81 ms | 1.03 ms → 1.03 ms | 1696.9 → 1736.9 | 261.1 ms → 262.7 ms | 147.4 MiB → 147.6 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.47 ms → 0.47 ms | 0.52 ms → 0.52 ms | 2530.7 → 2641.5 | 49.7 ms → 49.8 ms   | 82.1 MiB → 81.9 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.61 ms → 0.60 ms | 0.82 ms → 0.83 ms | 1734.2 → 1835.9 | 103.1 ms → 104.5 ms | 122.0 MiB → 122.1 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.71 ms → 0.71 ms | 0.84 ms → 0.86 ms | 2013.1 → 2083.1 | 189.2 ms → 191.4 ms | 135.7 MiB → 135.7 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.85 ms → 0.85 ms | 1.16 ms → 1.16 ms | 1582.7 → 1595.2 | 267.6 ms → 279.2 ms | 165.8 MiB → 160.7 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.46 ms → 0.46 ms | 0.53 ms → 0.52 ms | 2688.6 → 2806.4 | 48.5 ms → 50.0 ms   | 86.7 MiB → 89.2 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.56 ms → 0.57 ms | 0.85 ms → 0.84 ms | 2058.7 → 2054.1 | 110.7 ms → 110.6 ms | 132.2 MiB → 132.6 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 939.6 → 985.3   | 1.28 ms → 1.22 ms | 115.3 MiB → 116.0 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1682.1 → 1565.7 | 1.26 ms → 1.37 ms | 118.1 MiB → 117.5 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 2261.5 → 2134.1 | 1.37 ms → 1.46 ms | 119.6 MiB → 119.4 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2462.1 → 2461.5 | 1.44 ms → 1.47 ms | 133.4 MiB → 119.7 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2575.3 → 2535.6 | 1.48 ms → 1.50 ms | 125.7 MiB → 127.4 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 2464.7 → 2458.6 | 1.26 ms → 1.26 ms | 137.6 MiB → 138.2 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 678.0 → 689.6   | 2.29 ms → 2.23 ms | 189.6 MiB → 193.2 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 1122.5 → 1145.1 | 2.53 ms → 2.50 ms | 239.6 MiB → 242.1 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1250.9 → 1241.7 | 3.17 ms → 3.20 ms | 342.5 MiB → 333.5 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 998.0 → 1170.7  | 3.99 ms → 3.40 ms | 513.1 MiB → 496.8 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 940.1 → 856.2   | 4.24 ms → 4.65 ms | 814.2 MiB → 890.8 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1918.8 → 1974.8 | 2.07 ms → 2.02 ms | 333.7 MiB → 350.3 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 1003.3 → 1042.6 | 1.24 ms → 1.21 ms | 86.8 MiB → 87.7 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1658.5 → 1635.8 | 1.33 ms → 1.35 ms | 89.3 MiB → 93.2 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 2221.4 → 2210.5 | 1.46 ms → 1.46 ms | 92.4 MiB → 92.8 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 2521.8 → 2420.7 | 1.44 ms → 1.53 ms | 97.3 MiB → 98.5 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2592.7 → 2522.1 | 1.48 ms → 1.51 ms | 102.5 MiB → 99.6 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 2569.6 → 2520.9 | 1.24 ms → 1.25 ms | 108.2 MiB → 108.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 729.2 → 732.6   | 2.37 ms → 2.38 ms | 148.8 MiB → 146.8 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 888.2 → 922.6   | 3.94 ms → 3.83 ms | 210.9 MiB → 217.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 779.0 → 758.4   | 5.08 ms → 5.21 ms | 308.8 MiB → 308.6 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 622.7 → 607.0   | 6.34 ms → 6.51 ms | 479.4 MiB → 489.2 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 423.7 → 425.9   | 9.30 ms → 9.23 ms | 766.6 MiB → 777.9 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1469.5 → 1447.0 | 2.69 ms → 2.73 ms | 348.3 MiB → 346.3 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 2464.7 → 2458.6       | -0.9%  | -1.3% to +4.5% |
| Node.js | CPU per invoice  | 1.26 ms → 1.26 ms     | +0.9%  | -3.7% to +1.8% |
| Node.js | CPU cores in use | 3.12 → 3.13           | +0.2%  | -0.2% to +0.8% |
| Node.js | Peak RSS         | 137.6 MiB → 138.2 MiB | +0.8%  | -3.0% to +3.9% |
| Bun     | Docs/s           | 2569.6 → 2520.9       | -0.4%  | -2.8% to +0.5% |
| Bun     | CPU per invoice  | 1.24 ms → 1.25 ms     | +0.5%  | +0.1% to +2.4% |
| Bun     | CPU cores in use | 3.18 → 3.19           | +0.2%  | -1.2% to +2.2% |
| Bun     | Peak RSS         | 108.2 MiB → 108.5 MiB | -0.8%  | -2.8% to +5.1% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s         | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | -------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 393.0 → 553.5  | 0.42× → 0.56×   | 2.87 ms → 2.16 ms | +1.59 ms (+125 %) → +0.93 ms (+76 %) | 236.2 MiB → 218.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 575.2 → 1167.4 | 0.25× → 0.55×   | 3.22 ms → 2.48 ms | +1.84 ms (+134 %) → +1.02 ms (+70 %) | 255.1 MiB → 229.7 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 307.3 → 430.2  | 0.45× → 0.62×   | 4.20 ms → 3.26 ms | +1.92 ms (+84 %) → +1.03 ms (+46 %)  | 290.6 MiB → 298.7 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 614.9 → 843.7  | 0.49× → 0.68×   | 6.48 ms → 4.69 ms | +3.31 ms (+105 %) → +1.50 ms (+47 %) | 442.2 MiB → 440.6 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 395.7 → 562.6  | 0.39× → 0.54×   | 2.90 ms → 2.20 ms | +1.66 ms (+134 %) → +0.99 ms (+82 %) | 101.1 MiB → 100.9 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 553.9 → 1129.6 | 0.25× → 0.51×   | 3.66 ms → 2.66 ms | +2.19 ms (+150 %) → +1.20 ms (+82 %) | 108.2 MiB → 112.1 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 315.2 → 450.1  | 0.43× → 0.61×   | 4.38 ms → 3.44 ms | +2.01 ms (+85 %) → +1.06 ms (+44 %)  | 150.2 MiB → 157.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 389.3 → 513.0  | 0.50× → 0.68×   | 10.1 ms → 7.71 ms | +5.05 ms (+100 %) → +2.51 ms (+48 %) | 337.8 MiB → 344.2 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99        | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------ | --------------------- |
| Node.js | Native | 1           | 400      | 1946.7 → 1896.2 | 0.47 ms → 0.47 ms | 0.87 ms → 1.02 ms  | 111.3 MiB → 112.9 MiB |
| Node.js | Native | 4           | 400      | 3418.3 → 3302.1 | 1.01 ms → 1.05 ms | 2.61 ms → 2.88 ms  | 116.0 MiB → 116.4 MiB |
| Node.js | Native | 16          | 400      | 3751.1 → 3875.3 | 3.96 ms → 4.08 ms | 8.78 ms → 7.06 ms  | 117.5 MiB → 116.6 MiB |
| Node.js | Native | 64          | 640      | 4139.3 → 4133.3 | 13.6 ms → 14.2 ms | 28.9 ms → 32.9 ms  | 135.1 MiB → 136.3 MiB |
| Node.js | WASM   | 1           | 400      | 1029.2 → 989.1  | 0.76 ms → 0.77 ms | 2.57 ms → 2.34 ms  | 154.1 MiB → 155.3 MiB |
| Node.js | WASM   | 4           | 400      | 992.5 → 1000.7  | 3.07 ms → 3.17 ms | 10.1 ms → 17.4 ms  | 159.8 MiB → 151.6 MiB |
| Node.js | WASM   | 16          | 400      | 1033.8 → 1001.6 | 12.2 ms → 12.7 ms | 37.0 ms → 37.7 ms  | 159.9 MiB → 157.6 MiB |
| Node.js | WASM   | 64          | 640      | 1132.5 → 1132.5 | 47.5 ms → 48.0 ms | 120.0 ms → 92.7 ms | 168.4 MiB → 167.9 MiB |
| Bun     | Native | 1           | 400      | 1584.4 → 1672.2 | 0.52 ms → 0.52 ms | 2.44 ms → 2.20 ms  | 86.2 MiB → 87.2 MiB   |
| Bun     | Native | 4           | 400      | 2912.7 → 2997.8 | 1.18 ms → 1.13 ms | 3.38 ms → 3.05 ms  | 92.9 MiB → 95.1 MiB   |
| Bun     | Native | 16          | 400      | 3325.2 → 3263.3 | 4.53 ms → 4.76 ms | 9.96 ms → 9.65 ms  | 95.9 MiB → 97.0 MiB   |
| Bun     | Native | 64          | 640      | 3700.4 → 3668.6 | 16.4 ms → 16.2 ms | 30.0 ms → 29.0 ms  | 106.8 MiB → 103.8 MiB |
| Bun     | WASM   | 1           | 400      | 1086.8 → 1027.7 | 0.70 ms → 0.93 ms | 3.40 ms → 3.06 ms  | 139.5 MiB → 136.3 MiB |
| Bun     | WASM   | 4           | 400      | 1119.6 → 1073.4 | 2.75 ms → 3.22 ms | 13.5 ms → 9.19 ms  | 141.5 MiB → 141.0 MiB |
| Bun     | WASM   | 16          | 400      | 1104.5 → 1118.3 | 12.1 ms → 13.1 ms | 32.2 ms → 29.2 ms  | 140.7 MiB → 148.3 MiB |
| Bun     | WASM   | 64          | 640      | 1288.7 → 1225.2 | 39.1 ms → 48.2 ms | 95.1 ms → 91.2 ms  | 151.7 MiB → 152.4 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1622.6 ms → 1584.3 ms | 1622.9 ms → 1643.7 ms | 0.62 → 0.63 | – → –       | 1.41 GiB → 1.44 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 2977.5 ms → 3018.0 ms | 2981.4 ms → 3024.1 ms | 0.34 → 0.33 | – → –       | 1.75 GiB → 1.73 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1572.2 ms → 1584.3 ms | 1575.3 ms → 1586.9 ms | 0.64 → 0.63 | – → –       | 1.33 GiB → 1.32 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 2976.1 ms → 3016.8 ms | 2996.3 ms → 3025.3 ms | 0.34 → 0.33 | – → –       | 1.51 GiB → 1.45 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 241.0 ms → 247.4 ms | 244.6 ms → 258.8 ms | 4.13 → 4.07 | 509.2 ms → 513.4 ms | 315.7 MiB → 292.5 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 338.6 ms → 337.6 ms | 344.7 ms → 344.2 ms | 2.94 → 2.97 | 925.4 ms → 934.2 ms | 294.8 MiB → 274.3 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 239.3 ms → 242.6 ms | 243.9 ms → 253.1 ms | 4.18 → 4.17 | 364.4 ms → 366.8 ms | 249.8 MiB → 241.7 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 311.6 ms → 309.6 ms | 314.8 ms → 312.8 ms | 3.22 → 3.23 | 651.6 ms → 674.7 ms | 230.4 MiB → 230.8 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.54 ms → 1.53 ms | 2.73 ms → 2.86 ms | 5.08 ms → 5.15 ms | 3282.9 → 3248.5 | 159.8 MiB → 158.4 MiB |
| Node.js | WASM   | 8           | 7.43 ms → 7.61 ms | 14.4 ms → 14.5 ms | 15.1 ms → 15.4 ms | 995.4 → 985.0   | 167.8 MiB → 166.8 MiB |
| Bun     | Native | 8           | 2.00 ms → 2.05 ms | 3.30 ms → 3.22 ms | 5.03 ms → 5.16 ms | 3138.0 → 3107.9 | 95.9 MiB → 95.5 MiB   |
| Bun     | WASM   | 8           | 6.92 ms → 6.85 ms | 12.6 ms → 12.6 ms | 13.6 ms → 13.5 ms | 1130.9 → 1132.5 | 140.7 MiB → 139.4 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread         |
| ------- | ---------------- | ----------------- | ------ | -------------- |
| Node.js | Timer drift p99  | 1.54 ms → 1.53 ms | -1.0%  | -9.2% to +7.6% |
| Node.js | PDFs/s           | 3282.9 → 3248.5   | -1.1%  | -1.6% to +0.2% |
| Node.js | CPU per PDF      | 1.00 ms → 1.01 ms | +0.9%  | +0.8% to +1.4% |
| Node.js | CPU cores in use | 3.29 → 3.30       | -0.1%  | -0.7% to +1.1% |
| Bun     | Timer drift p99  | 2.00 ms → 2.05 ms | +2.3%  | -3.5% to +6.1% |
| Bun     | PDFs/s           | 3138.0 → 3107.9   | -1.0%  | -1.7% to +0.2% |
| Bun     | CPU per PDF      | 1.01 ms → 1.02 ms | +0.5%  | -0.5% to +1.3% |
| Bun     | CPU cores in use | 3.16 → 3.15       | -0.4%  | -0.8% to +0.3% |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 143 / 167 ms   | 238 / 258 ms    | 210 / 219 ms     | 174 / 189 ms   |
| 100-page text report                        | 168 / 185 ms   | 363 / 391 ms    | 208 / 211 ms     | 177 / 189 ms   |
| 500-page statement                          | 183 / 188 ms   | 370 / 398 ms    | 221 / 235 ms     | 192 / 205 ms   |
| 100-page text report by pdfmake             | 174 / 204 ms   | 361 / 376 ms    | 224 / 236 ms     | 197 / 217 ms   |
| 1-page invoice, 10 Mbit/s                   | 600 / 610 ms   | 287 / 298 ms    | 769 / 774 ms     | 656 / 683 ms   |
| 100-page text report, 10 Mbit/s             | 727 / 737 ms   | 454 / 474 ms    | 943 / 959 ms     | 831 / 850 ms   |
| 500-page statement, 10 Mbit/s               | 796 / 804 ms   | 1540 / 1545 ms  | 1089 / 1104 ms   | 972 / 987 ms   |
| 100-page text report by pdfmake, 10 Mbit/s  | 1164 / 1175 ms | 777 / 787 ms    | 1402 / 1421 ms   | 1289 / 1304 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 535 / 545 ms   | –               | 692 / 701 ms     | 594 / 602 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 735 / 740 ms   | –               | 1019 / 1026 ms   | 917 / 922 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 176 / 184 ms   | 299 / 318 ms    | 244 / 270 ms     | 208 / 219 ms   |
| 500-page statement, 10 Mbit/s, second visit | 438 / 452 ms   | 1546 / 1557 ms  | 551 / 556 ms     | 522 / 535 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.1 / 4.2 ms   | 5.4 / 5.5 ms   |
| 100-page text report, 200%            | 9.5 / 9.7 ms   | 8.3 / 8.5 ms   |
| 500-page statement, 100%              | 3.9 / 4.0 ms   | 5.5 / 5.8 ms   |
| 500-page statement, 200%              | 9.2 / 9.4 ms   | 7.9 / 8.1 ms   |
| 100-page text report by pdfmake, 100% | 6.0 / 6.3 ms   | 9.4 / 9.7 ms   |
| 100-page text report by pdfmake, 200% | 11.5 / 11.9 ms | 11.8 / 12.4 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.2 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.2 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.3, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.2 values were themselves projected onto the published v1.3.1 run. [Published v1.3.2 results](https://github.com/RentnerKev/RentnerPDF/blob/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf/README.md#performance)

| Focus area                                          | Published v1.3.2         | Re-measured v1.3.2       | Factors        | Projected v1.3.3         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1863.3 docs/s, 126.2 MiB | 2464.7 docs/s, 137.6 MiB | ×0.756, ×0.917 | 1847.0 docs/s, 127.3 MiB |
| HTTP invoice server, timer drift p99                | 0.91 ms at 3895.1 PDFs/s | 1.54 ms at 3282.9 PDFs/s | ×0.588, ×1.186 | 0.90 ms at 3854.1 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB      | 241.0 ms, 315.7 MiB      | ×1.046, ×1.032 | 258.8 ms, 301.7 MiB      |
| 100-page text report                                | 30.3 ms, 180.0 MiB       | 29.5 ms, 179.9 MiB       | ×1.025, ×1.000 | 30.3 ms, 180.7 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.2 (UTC) | v1.3.3 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S4             | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S11            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |
| S13            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-24   | 2026-12-24   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 51473828001 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
