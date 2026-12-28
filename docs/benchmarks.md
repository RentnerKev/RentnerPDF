# RentnerPDF v1.4.0 vs v1.3.3 benchmarks

Each measurement reads **v1.3.3 → v1.4.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.3 (`63a944a`)](https://github.com/RentnerKev/RentnerPDF/commit/63a944a378c7b1faecd146065ba58e14b21d5b91) · [v1.4.0 (`d63e0fc`)](https://github.com/RentnerKev/RentnerPDF/commit/d63e0fc5218da11219a7c4de320fe09154739213) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/52334097370) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.3 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.31 ms → 0.32 ms | 0.59 ms → 0.60 ms | 13624.7 → 12829.6 | 164.4 ms → 167.4 ms | 124.3 MiB → 124.1 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.38 ms → 0.38 ms | 0.45 ms → 0.45 ms | 8029.9 → 7651.8   | 234.6 ms → 237.0 ms | 141.6 MiB → 144.4 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.17 ms → 0.17 ms | 0.22 ms → 0.22 ms | 14310.2 → 14060.9 | 40.3 ms → 41.1 ms   | 73.0 MiB → 74.0 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.22 ms → 0.23 ms | 0.29 ms → 0.29 ms | 8191.5 → 7382.3   | 81.7 ms → 85.6 ms   | 111.2 MiB → 116.7 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.11 ms → 1.12 ms | 1.38 ms → 1.41 ms | 1245.0 → 1331.3 | 165.8 ms → 173.1 ms | 141.2 MiB → 142.4 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.32 ms → 1.30 ms | 1.70 ms → 1.70 ms | 919.7 → 956.5   | 256.9 ms → 276.7 ms | 171.3 MiB → 179.2 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.79 ms → 0.78 ms | 0.88 ms → 0.88 ms | 1566.0 → 1579.7 | 40.5 ms → 46.1 ms   | 91.6 MiB → 94.7 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.96 ms → 0.97 ms | 1.32 ms → 1.33 ms | 1150.2 → 1161.1 | 94.9 ms → 101.6 ms  | 134.8 MiB → 138.5 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 25.6 ms → 26.1 ms | 26.3 ms → 26.9 ms | 39.1 → 39.0 | 200.5 ms → 205.6 ms | 179.4 MiB → 180.4 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 54.8 ms → 55.6 ms | 57.7 ms → 58.0 ms | 18.3 → 18.4 | 368.2 ms → 360.3 ms | 221.1 MiB → 227.1 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 25.2 ms → 26.3 ms | 26.6 ms → 27.1 ms | 39.9 → 38.2 | 72.7 ms → 79.2 ms   | 119.1 MiB → 120.3 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 55.6 ms → 55.9 ms | 61.7 ms → 62.7 ms | 18.1 → 17.9 | 213.1 ms → 219.0 ms | 177.2 MiB → 180.4 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 85.5 ms → 81.6 ms   | 90.1 ms → 85.7 ms   | 11.8 → 12.2 | 321.1 ms → 316.3 ms | 199.4 MiB → 199.1 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 132.0 ms → 127.5 ms | 136.9 ms → 130.9 ms | 7.61 → 7.91 | 527.4 ms → 520.3 ms | 214.4 MiB → 209.0 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 82.2 ms → 77.6 ms   | 83.4 ms → 81.4 ms   | 12.0 → 12.5 | 181.4 ms → 171.9 ms | 147.1 MiB → 148.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 119.2 ms → 116.6 ms | 123.6 ms → 120.8 ms | 8.37 → 7.72 | 383.3 ms → 388.4 ms | 163.4 MiB → 164.8 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.83 ms → 1.84 ms | 1.99 ms → 1.99 ms | 581.1 → 599.1 | 180.9 ms → 179.9 ms | 192.8 MiB → 189.3 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.11 ms → 2.16 ms | 2.81 ms → 2.90 ms | 492.9 → 488.1 | 289.0 ms → 297.0 ms | 226.0 MiB → 205.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.66 ms → 1.63 ms | 1.89 ms → 1.88 ms | 687.5 → 659.9 | 52.7 ms → 53.3 ms   | 107.8 MiB → 113.5 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.03 ms → 2.03 ms | 2.46 ms → 2.73 ms | 565.2 → 556.6 | 131.6 ms → 132.1 ms | 164.1 MiB → 166.8 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.81 ms → 0.87 ms | 0.98 ms → 1.00 ms | 2388.9 → 2351.8 | 200.2 ms → 194.9 ms | 125.3 MiB → 126.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.05 ms → 0.91 ms | 1.35 ms → 1.19 ms | 1760.5 → 1634.2 | 269.7 ms → 275.7 ms | 159.7 MiB → 150.2 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.50 ms → 0.51 ms | 0.63 ms → 0.62 ms | 2454.3 → 2572.0 | 53.2 ms → 54.6 ms   | 83.9 MiB → 83.3 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.67 ms → 0.62 ms | 1.02 ms → 0.88 ms | 1833.5 → 1654.2 | 107.6 ms → 111.2 ms | 118.9 MiB → 127.6 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.76 ms → 0.82 ms | 0.95 ms → 1.06 ms | 2035.0 → 1996.9 | 196.6 ms → 200.3 ms | 136.1 MiB → 136.7 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.92 ms → 0.93 ms | 1.30 ms → 1.32 ms | 1555.7 → 1556.0 | 283.2 ms → 290.8 ms | 167.7 MiB → 172.6 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.47 ms → 0.48 ms | 0.55 ms → 0.56 ms | 2542.0 → 2430.3 | 51.3 ms → 52.7 ms   | 89.1 MiB → 93.8 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.59 ms → 0.59 ms | 0.88 ms → 0.91 ms | 1903.7 → 1905.0 | 114.5 ms → 117.0 ms | 130.7 MiB → 133.1 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 1069.7 → 995.6  | 1.11 ms → 1.21 ms | 115.1 MiB → 115.5 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1651.4 → 1669.2 | 1.26 ms → 1.27 ms | 118.7 MiB → 118.2 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 2242.9 → 2173.3 | 1.39 ms → 1.44 ms | 120.9 MiB → 121.3 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2675.5 → 2454.9 | 1.36 ms → 1.46 ms | 119.6 MiB → 120.5 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2570.7 → 2534.2 | 1.49 ms → 1.51 ms | 127.5 MiB → 129.4 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 2437.4 → 2453.2 | 1.28 ms → 1.27 ms | 139.3 MiB → 139.0 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 648.3 → 624.8   | 2.43 ms → 2.61 ms | 187.3 MiB → 185.0 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 1088.9 → 1059.3 | 2.58 ms → 2.76 ms | 231.6 MiB → 235.3 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1286.3 → 1106.0 | 3.10 ms → 3.60 ms | 332.0 MiB → 338.8 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1166.8 → 950.6  | 3.41 ms → 4.17 ms | 526.1 MiB → 511.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1013.9 → 930.0  | 3.93 ms → 4.28 ms | 818.0 MiB → 851.6 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1896.2 → 1855.0 | 2.09 ms → 2.15 ms | 347.8 MiB → 354.5 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 1009.4 → 1056.2 | 1.24 ms → 1.20 ms | 87.2 MiB → 90.4 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1629.1 → 1627.3 | 1.34 ms → 1.37 ms | 93.1 MiB → 91.2 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 2167.3 → 2087.7 | 1.49 ms → 1.55 ms | 94.8 MiB → 93.8 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 2426.8 → 2398.2 | 1.52 ms → 1.55 ms | 96.8 MiB → 98.5 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2494.8 → 2443.7 | 1.52 ms → 1.56 ms | 103.8 MiB → 103.6 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 2512.0 → 2550.2 | 1.27 ms → 1.24 ms | 108.1 MiB → 108.2 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 723.7 → 699.9   | 2.36 ms → 2.53 ms | 146.6 MiB → 149.4 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 927.7 → 792.1   | 3.78 ms → 4.44 ms | 209.1 MiB → 213.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 779.4 → 682.0   | 5.05 ms → 5.81 ms | 315.3 MiB → 315.6 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 656.3 → 615.2   | 6.01 ms → 6.41 ms | 493.0 MiB → 503.7 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 447.3 → 414.4   | 8.85 ms → 9.48 ms | 785.6 MiB → 811.2 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1469.4 → 1420.1 | 2.69 ms → 2.80 ms | 348.3 MiB → 359.0 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 2437.4 → 2453.2       | +0.5%  | -0.3% to +1.9% |
| Node.js | CPU per invoice  | 1.28 ms → 1.27 ms     | -1.1%  | -2.5% to -0.3% |
| Node.js | CPU cores in use | 3.13 → 3.11           | -0.8%  | -1.5% to +0.1% |
| Node.js | Peak RSS         | 139.3 MiB → 139.0 MiB | -0.1%  | -1.5% to +2.5% |
| Bun     | Docs/s           | 2512.0 → 2550.2       | +1.6%  | -0.4% to +6.6% |
| Bun     | CPU per invoice  | 1.27 ms → 1.24 ms     | -2.1%  | -5.4% to -1.7% |
| Bun     | CPU cores in use | 3.20 → 3.17           | -0.8%  | -2.1% to +0.9% |
| Bun     | Peak RSS         | 108.1 MiB → 108.2 MiB | 0.0%   | -2.5% to +2.7% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice               | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | --------------- | ----------------- | ----------------------------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 547.8 → 529.8   | 0.51× → 0.53×   | 2.17 ms → 2.26 ms | +1.06 ms (+95 %) → +1.05 ms (+87 %) | 219.0 MiB → 220.4 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1169.9 → 1114.7 | 0.52× → 0.51×   | 2.54 ms → 2.66 ms | +1.16 ms (+83 %) → +1.22 ms (+85 %) | 250.6 MiB → 228.1 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 419.8 → 411.4   | 0.65× → 0.66×   | 3.40 ms → 3.43 ms | +0.97 ms (+40 %) → +0.82 ms (+31 %) | 295.4 MiB → 297.7 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 866.4 → 793.7   | 0.67× → 0.72×   | 4.57 ms → 4.99 ms | +1.48 ms (+48 %) → +1.39 ms (+39 %) | 454.9 MiB → 451.3 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 593.7 → 546.9   | 0.59× → 0.52×   | 2.05 ms → 2.25 ms | +0.81 ms (+65 %) → +1.05 ms (+88 %) | 103.9 MiB → 100.9 MiB |
| Bun     | Native | 1,000    | 4                | Async   | 1205.3 → 1140.1 | 0.56× → 0.55×   | 2.53 ms → 2.67 ms | +1.05 ms (+70 %) → +1.13 ms (+73 %) | 113.7 MiB → 110.7 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 445.9 → 436.6   | 0.62× → 0.62×   | 3.45 ms → 3.55 ms | +1.09 ms (+46 %) → +1.01 ms (+40 %) | 154.3 MiB → 158.2 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 515.2 → 486.5   | 0.66× → 0.71×   | 7.66 ms → 8.13 ms | +2.61 ms (+52 %) → +2.32 ms (+40 %) | 343.5 MiB → 347.9 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1777.3 → 1739.4 | 0.49 ms → 0.55 ms | 1.85 ms → 0.95 ms   | 112.8 MiB → 114.1 MiB |
| Node.js | Native | 4           | 400      | 3284.6 → 3264.7 | 1.07 ms → 1.09 ms | 2.58 ms → 2.95 ms   | 117.0 MiB → 117.6 MiB |
| Node.js | Native | 16          | 400      | 3753.0 → 3905.5 | 3.92 ms → 3.76 ms | 8.86 ms → 8.26 ms   | 117.5 MiB → 117.1 MiB |
| Node.js | Native | 64          | 640      | 4005.0 → 3958.5 | 14.4 ms → 15.2 ms | 32.2 ms → 27.4 ms   | 135.7 MiB → 136.1 MiB |
| Node.js | WASM   | 1           | 400      | 942.5 → 831.9   | 0.79 ms → 0.81 ms | 5.42 ms → 3.85 ms   | 153.9 MiB → 154.2 MiB |
| Node.js | WASM   | 4           | 400      | 962.0 → 960.0   | 3.18 ms → 3.27 ms | 16.5 ms → 9.78 ms   | 154.1 MiB → 159.2 MiB |
| Node.js | WASM   | 16          | 400      | 939.0 → 958.3   | 14.3 ms → 13.2 ms | 40.5 ms → 38.6 ms   | 158.3 MiB → 157.3 MiB |
| Node.js | WASM   | 64          | 640      | 1045.2 → 1050.0 | 51.1 ms → 50.4 ms | 136.9 ms → 140.3 ms | 175.6 MiB → 171.4 MiB |
| Bun     | Native | 1           | 400      | 1556.3 → 1541.1 | 0.56 ms → 0.55 ms | 1.86 ms → 1.70 ms   | 85.4 MiB → 87.4 MiB   |
| Bun     | Native | 4           | 400      | 2782.3 → 2894.8 | 1.20 ms → 1.20 ms | 3.58 ms → 3.57 ms   | 93.6 MiB → 92.9 MiB   |
| Bun     | Native | 16          | 400      | 3073.9 → 3067.3 | 4.87 ms → 4.93 ms | 9.82 ms → 10.4 ms   | 97.3 MiB → 96.5 MiB   |
| Bun     | Native | 64          | 640      | 3520.7 → 3408.4 | 16.9 ms → 17.2 ms | 37.6 ms → 35.1 ms   | 100.9 MiB → 100.8 MiB |
| Bun     | WASM   | 1           | 400      | 952.1 → 949.1   | 1.00 ms → 0.96 ms | 3.95 ms → 3.76 ms   | 135.9 MiB → 140.0 MiB |
| Bun     | WASM   | 4           | 400      | 978.2 → 1041.9  | 3.92 ms → 3.18 ms | 9.56 ms → 9.88 ms   | 139.7 MiB → 141.4 MiB |
| Bun     | WASM   | 16          | 400      | 1042.8 → 1032.1 | 12.6 ms → 12.8 ms | 35.3 ms → 32.5 ms   | 141.2 MiB → 148.6 MiB |
| Bun     | WASM   | 64          | 640      | 1177.3 → 1172.9 | 45.6 ms → 47.6 ms | 105.4 ms → 102.6 ms | 152.0 MiB → 150.1 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1623.3 ms → 1657.0 ms | 1676.4 ms → 1659.9 ms | 0.62 → 0.60 | – → –       | 1.43 GiB → 1.49 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3097.3 ms → 3104.9 ms | 3097.8 ms → 3108.1 ms | 0.32 → 0.32 | – → –       | 1.71 GiB → 1.74 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1588.0 ms → 1590.1 ms | 1607.8 ms → 1615.6 ms | 0.63 → 0.63 | – → –       | 1.33 GiB → 1.34 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3170.9 ms → 3161.5 ms | 3174.8 ms → 3164.9 ms | 0.32 → 0.32 | – → –       | 1.50 GiB → 1.48 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 183.2 ms → 183.9 ms | 190.4 ms → 186.7 ms | 5.30 → 5.34 | 403.0 ms → 412.9 ms | 319.3 MiB → 295.2 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 253.9 ms → 254.5 ms | 258.6 ms → 263.5 ms | 3.98 → 3.92 | 741.2 ms → 759.5 ms | 279.6 MiB → 281.5 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 172.4 ms → 182.1 ms | 181.1 ms → 188.0 ms | 5.87 → 5.43 | 277.2 ms → 301.9 ms | 246.2 MiB → 267.4 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 238.1 ms → 240.8 ms | 247.1 ms → 245.9 ms | 4.12 → 4.20 | 516.3 ms → 531.8 ms | 232.1 MiB → 232.9 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.55 ms → 1.48 ms | 2.74 ms → 2.64 ms | 5.10 ms → 5.18 ms | 3251.1 → 3399.3 | 159.1 MiB → 161.2 MiB |
| Node.js | WASM   | 8           | 7.43 ms → 7.52 ms | 14.2 ms → 14.5 ms | 15.3 ms → 15.2 ms | 988.1 → 996.0   | 171.8 MiB → 171.3 MiB |
| Bun     | Native | 8           | 1.95 ms → 1.95 ms | 3.11 ms → 2.97 ms | 5.03 ms → 5.02 ms | 3107.2 → 3167.5 | 94.9 MiB → 95.9 MiB   |
| Bun     | WASM   | 8           | 6.72 ms → 6.57 ms | 12.2 ms → 12.1 ms | 13.8 ms → 13.4 ms | 1113.3 → 1145.2 | 136.9 MiB → 138.9 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread          |
| ------- | ---------------- | ----------------- | ------ | --------------- |
| Node.js | Timer drift p99  | 1.55 ms → 1.48 ms | -3.9%  | -10.6% to -0.5% |
| Node.js | PDFs/s           | 3251.1 → 3399.3   | +4.5%  | +3.3% to +5.5%  |
| Node.js | CPU per PDF      | 1.01 ms → 1.00 ms | -1.3%  | -1.9% to -0.2%  |
| Node.js | CPU cores in use | 3.29 → 3.40       | +3.5%  | +2.3% to +4.0%  |
| Bun     | Timer drift p99  | 1.95 ms → 1.95 ms | +0.3%  | -7.8% to +3.9%  |
| Bun     | PDFs/s           | 3107.2 → 3167.5   | +2.0%  | +1.0% to +2.3%  |
| Bun     | CPU per PDF      | 1.02 ms → 1.00 ms | -2.2%  | -2.8% to -1.5%  |
| Bun     | CPU cores in use | 3.17 → 3.16       | -0.4%  | -0.7% to +0.2%  |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 205 / 227 ms   | 339 / 356 ms    | 305 / 324 ms     | 252 / 265 ms   |
| 100-page text report                        | 233 / 247 ms   | 443 / 456 ms    | 298 / 309 ms     | 243 / 270 ms   |
| 500-page statement                          | 270 / 287 ms   | 471 / 476 ms    | 310 / 327 ms     | 258 / 272 ms   |
| 100-page text report by pdfmake             | 258 / 288 ms   | 456 / 473 ms    | 324 / 340 ms     | 285 / 304 ms   |
| 1-page invoice, 10 Mbit/s                   | 637 / 648 ms   | 373 / 395 ms    | 830 / 839 ms     | 710 / 717 ms   |
| 100-page text report, 10 Mbit/s             | 782 / 788 ms   | 497 / 507 ms    | 1032 / 1041 ms   | 901 / 912 ms   |
| 500-page statement, 10 Mbit/s               | 852 / 861 ms   | 1571 / 1588 ms  | 1165 / 1170 ms   | 1050 / 1066 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1207 / 1220 ms | 809 / 817 ms    | 1482 / 1497 ms   | 1372 / 1387 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 567 / 570 ms   | –               | 740 / 746 ms     | 635 / 646 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 775 / 796 ms   | –               | 1081 / 1096 ms   | 980 / 987 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 221 / 240 ms   | 380 / 400 ms    | 323 / 334 ms     | 275 / 287 ms   |
| 500-page statement, 10 Mbit/s, second visit | 495 / 504 ms   | 1585 / 1594 ms  | 649 / 679 ms     | 605 / 616 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 7.0 / 7.1 ms   | 8.8 / 8.9 ms   |
| 100-page text report, 200%            | 15.2 / 15.8 ms | 13.2 / 13.5 ms |
| 500-page statement, 100%              | 6.4 / 6.8 ms   | 8.9 / 9.1 ms   |
| 500-page statement, 200%              | 14.5 / 14.8 ms | 12.3 / 12.6 ms |
| 100-page text report by pdfmake, 100% | 10.3 / 10.5 ms | 15.4 / 16.6 ms |
| 100-page text report by pdfmake, 200% | 18.8 / 19.4 ms | 18.9 / 19.9 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.3 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.3 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.4.0, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.3 values were themselves projected onto the published v1.3.2 run. [Published v1.3.3 results](https://github.com/RentnerKev/RentnerPDF/blob/63a944a378c7b1faecd146065ba58e14b21d5b91/README.md#performance)

| Focus area                                          | Published v1.3.3         | Re-measured v1.3.3       | Factors        | Projected v1.4.0         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1846.5 docs/s, 126.4 MiB | 2437.4 docs/s, 139.3 MiB | ×0.758, ×0.908 | 1856.2 docs/s, 126.4 MiB |
| HTTP invoice server, timer drift p99                | 0.93 ms at 3839.4 PDFs/s | 1.55 ms at 3251.1 PDFs/s | ×0.600, ×1.181 | 0.90 ms at 4013.2 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 250.0 ms, 315.5 MiB      | 183.2 ms, 319.3 MiB      | ×1.364, ×0.988 | 250.9 ms, 291.8 MiB      |
| 100-page text report                                | 30.7 ms, 185.3 MiB       | 25.6 ms, 179.4 MiB       | ×1.200, ×1.033 | 31.3 ms, 186.2 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.3 (UTC) | v1.4.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |
| S13            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-28   | 2026-12-28   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 52334097370 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
