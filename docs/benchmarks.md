# RentnerPDF v1.4.0 vs v1.3.3 benchmarks

Each measurement reads **v1.3.3 → v1.4.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.3 (`63a944a`)](https://github.com/RentnerKev/RentnerPDF/commit/63a944a378c7b1faecd146065ba58e14b21d5b91) · [v1.4.0 (`2488db9`)](https://github.com/RentnerKev/RentnerPDF/commit/2488db96201179795217a7eab69d33bbdd49df71) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/52478470778) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.3 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.24 ms → 0.24 ms | 0.39 ms → 0.40 ms | 12238.1 → 12944.7 | 155.4 ms → 160.0 ms | 124.4 MiB → 125.4 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.27 ms → 0.31 ms | 0.34 ms → 0.40 ms | 10133.4 → 9596.1  | 206.9 ms → 222.5 ms | 141.9 MiB → 140.3 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.11 ms → 0.11 ms | 0.15 ms → 0.15 ms | 17443.4 → 17252.5 | 43.3 ms → 42.3 ms   | 73.6 MiB → 73.1 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.15 ms → 0.15 ms | 0.20 ms → 0.21 ms | 15685.3 → 17583.4 | 81.3 ms → 83.6 ms   | 114.2 MiB → 116.0 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.85 ms → 0.88 ms | 1.03 ms → 1.13 ms | 1656.4 → 1719.9 | 159.9 ms → 172.7 ms | 140.3 MiB → 142.4 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.18 ms → 1.13 ms | 1.55 ms → 1.56 ms | 1166.4 → 1218.9 | 248.3 ms → 248.8 ms | 175.1 MiB → 172.5 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.62 ms → 0.63 ms | 0.70 ms → 0.72 ms | 2127.7 → 1946.9 | 43.4 ms → 46.2 ms   | 92.5 MiB → 94.1 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.79 ms → 0.80 ms | 1.08 ms → 1.11 ms | 1510.5 → 1557.9 | 96.2 ms → 98.5 ms   | 136.7 MiB → 144.4 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 23.3 ms → 23.7 ms | 24.4 ms → 25.6 ms | 42.2 → 43.7 | 187.8 ms → 191.6 ms | 180.2 MiB → 181.3 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 45.7 ms → 46.2 ms | 47.8 ms → 47.7 ms | 22.1 → 22.3 | 328.4 ms → 327.7 ms | 212.7 MiB → 212.2 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 23.8 ms → 24.3 ms | 25.1 ms → 25.6 ms | 43.8 → 41.0 | 73.0 ms → 74.7 ms   | 122.3 MiB → 120.7 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 49.4 ms → 49.0 ms | 52.7 ms → 54.0 ms | 20.5 → 19.6 | 190.0 ms → 195.1 ms | 178.9 MiB → 181.4 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 83.2 ms → 83.4 ms   | 85.7 ms → 84.8 ms   | 11.9 → 12.4 | 312.1 ms → 317.9 ms | 197.6 MiB → 198.9 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 132.7 ms → 128.3 ms | 134.8 ms → 134.1 ms | 7.58 → 7.94 | 522.2 ms → 516.0 ms | 209.6 MiB → 208.5 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 79.0 ms → 79.8 ms   | 81.7 ms → 80.8 ms   | 12.7 → 12.5 | 170.6 ms → 176.7 ms | 148.8 MiB → 148.4 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 119.4 ms → 117.1 ms | 121.6 ms → 119.4 ms | 8.36 → 8.59 | 378.4 ms → 388.4 ms | 160.8 MiB → 166.2 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.33 ms → 1.34 ms | 1.68 ms → 1.61 ms | 890.8 → 860.9   | 177.1 ms → 174.3 ms | 187.5 MiB → 191.6 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.00 ms → 1.89 ms | 2.48 ms → 2.55 ms | 678.4 → 675.4   | 265.3 ms → 268.3 ms | 219.8 MiB → 227.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.18 ms → 1.21 ms | 1.33 ms → 1.40 ms | 1096.6 → 1110.7 | 55.5 ms → 53.9 ms   | 111.0 MiB → 113.8 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 1.69 ms → 1.60 ms | 2.52 ms → 2.39 ms | 799.3 → 805.1   | 120.1 ms → 122.4 ms | 159.2 MiB → 166.1 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.82 ms → 0.84 ms | 0.99 ms → 0.96 ms | 2592.4 → 2448.6 | 159.6 ms → 183.1 ms | 125.0 MiB → 126.1 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.84 ms → 0.87 ms | 1.13 ms → 1.17 ms | 1696.2 → 1650.3 | 226.9 ms → 231.2 ms | 158.0 MiB → 153.2 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.50 ms → 0.50 ms | 0.62 ms → 0.54 ms | 2626.6 → 3110.0 | 40.1 ms → 42.9 ms   | 78.9 MiB → 80.2 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.65 ms → 0.65 ms | 0.84 ms → 0.86 ms | 1782.7 → 1921.3 | 99.8 ms → 90.1 ms   | 117.9 MiB → 118.5 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.76 ms → 0.77 ms | 0.87 ms → 0.88 ms | 2676.1 → 2289.6 | 159.6 ms → 166.4 ms | 135.6 MiB → 136.7 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.83 ms → 0.86 ms | 1.05 ms → 1.09 ms | 1725.9 → 1515.4 | 266.8 ms → 265.8 ms | 166.4 MiB → 170.2 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.46 ms → 0.47 ms | 0.59 ms → 0.53 ms | 3530.0 → 3316.9 | 41.2 ms → 43.6 ms   | 87.1 MiB → 91.5 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.57 ms → 0.59 ms | 0.81 ms → 0.84 ms | 2373.9 → 2167.2 | 91.0 ms → 94.8 ms   | 132.0 MiB → 135.8 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 1060.2 → 1019.5 | 1.12 ms → 1.19 ms | 116.3 MiB → 117.4 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1704.0 → 1698.2 | 1.25 ms → 1.26 ms | 117.8 MiB → 118.2 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 2291.8 → 2180.8 | 1.36 ms → 1.43 ms | 119.6 MiB → 120.0 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2533.5 → 2477.9 | 1.40 ms → 1.46 ms | 120.0 MiB → 121.3 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2572.1 → 2602.9 | 1.49 ms → 1.45 ms | 128.9 MiB → 128.9 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 2348.0 → 2351.1 | 1.33 ms → 1.32 ms | 136.7 MiB → 139.8 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 698.1 → 656.1   | 2.19 ms → 2.44 ms | 187.2 MiB → 185.8 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 1165.1 → 1061.2 | 2.44 ms → 2.82 ms | 242.9 MiB → 234.9 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1295.8 → 1148.2 | 3.07 ms → 3.44 ms | 333.4 MiB → 349.8 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 1128.2 → 1109.9 | 3.53 ms → 3.59 ms | 501.7 MiB → 509.9 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 989.9 → 903.8   | 4.02 ms → 4.38 ms | 821.7 MiB → 844.5 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1937.5 → 1918.4 | 2.05 ms → 2.08 ms | 341.7 MiB → 362.3 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 995.2 → 1027.5  | 1.26 ms → 1.23 ms | 88.5 MiB → 92.4 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1590.7 → 1710.0 | 1.38 ms → 1.30 ms | 91.2 MiB → 90.2 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 2106.9 → 2177.0 | 1.54 ms → 1.50 ms | 95.8 MiB → 94.1 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 2403.5 → 2442.8 | 1.55 ms → 1.50 ms | 96.6 MiB → 95.8 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2340.9 → 2558.8 | 1.62 ms → 1.50 ms | 101.0 MiB → 100.8 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 2376.4 → 2395.6 | 1.33 ms → 1.31 ms | 108.3 MiB → 108.8 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 736.9 → 713.6   | 2.40 ms → 2.48 ms | 149.5 MiB → 148.6 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 911.0 → 847.7   | 3.76 ms → 4.18 ms | 214.9 MiB → 212.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 741.4 → 696.4   | 5.32 ms → 5.66 ms | 309.5 MiB → 320.3 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 599.0 → 657.7   | 6.60 ms → 6.00 ms | 487.3 MiB → 512.7 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 394.3 → 431.4   | 9.94 ms → 9.14 ms | 768.8 MiB → 818.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1505.9 → 1426.3 | 2.63 ms → 2.78 ms | 355.4 MiB → 366.3 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 2348.0 → 2351.1       | +0.7%  | -0.1% to +1.2% |
| Node.js | CPU per invoice  | 1.33 ms → 1.32 ms     | -1.4%  | -1.8% to +0.1% |
| Node.js | CPU cores in use | 3.13 → 3.10           | -0.6%  | -1.2% to 0.0%  |
| Node.js | Peak RSS         | 136.7 MiB → 139.8 MiB | +2.6%  | -0.8% to +7.5% |
| Bun     | Docs/s           | 2376.4 → 2395.6       | +0.8%  | -0.9% to +4.0% |
| Bun     | CPU per invoice  | 1.33 ms → 1.31 ms     | -2.0%  | -2.9% to -0.3% |
| Bun     | CPU cores in use | 3.17 → 3.14           | -1.0%  | -1.8% to +1.3% |
| Bun     | Peak RSS         | 108.3 MiB → 108.8 MiB | +1.0%  | -1.2% to +2.0% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice               | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | --------------- | ----------------- | ----------------------------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 546.4 → 542.6   | 0.52× → 0.53×   | 2.17 ms → 2.20 ms | +1.05 ms (+94 %) → +1.02 ms (+86 %) | 226.6 MiB → 224.5 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1171.9 → 1076.9 | 0.51× → 0.49×   | 2.53 ms → 2.73 ms | +1.17 ms (+86 %) → +1.30 ms (+91 %) | 229.8 MiB → 229.8 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 431.5 → 409.6   | 0.62× → 0.62×   | 3.26 ms → 3.47 ms | +1.07 ms (+49 %) → +1.04 ms (+43 %) | 292.6 MiB → 294.5 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 847.4 → 789.2   | 0.65× → 0.69×   | 4.68 ms → 5.04 ms | +1.61 ms (+52 %) → +1.60 ms (+46 %) | 463.5 MiB → 446.6 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 593.6 → 573.2   | 0.60× → 0.56×   | 2.07 ms → 2.15 ms | +0.81 ms (+64 %) → +0.93 ms (+76 %) | 101.9 MiB → 99.0 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 1232.3 → 1125.2 | 0.58× → 0.52×   | 2.47 ms → 2.70 ms | +0.93 ms (+61 %) → +1.20 ms (+80 %) | 114.5 MiB → 112.5 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 470.1 → 434.8   | 0.64× → 0.61×   | 3.26 ms → 3.61 ms | +0.86 ms (+36 %) → +1.14 ms (+46 %) | 157.9 MiB → 158.9 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 547.7 → 464.3   | 0.74× → 0.67×   | 7.23 ms → 8.50 ms | +1.90 ms (+36 %) → +2.84 ms (+50 %) | 341.2 MiB → 354.6 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1718.8 → 1912.0 | 0.57 ms → 0.48 ms | 0.91 ms → 1.41 ms   | 112.5 MiB → 112.7 MiB |
| Node.js | Native | 4           | 400      | 3274.1 → 3366.1 | 1.09 ms → 1.03 ms | 2.57 ms → 3.27 ms   | 116.1 MiB → 116.4 MiB |
| Node.js | Native | 16          | 400      | 3714.0 → 3810.3 | 3.81 ms → 3.83 ms | 11.2 ms → 9.06 ms   | 117.0 MiB → 118.2 MiB |
| Node.js | Native | 64          | 640      | 3997.3 → 4064.2 | 14.3 ms → 13.6 ms | 32.6 ms → 30.4 ms   | 135.8 MiB → 136.2 MiB |
| Node.js | WASM   | 1           | 400      | 951.0 → 944.0   | 0.78 ms → 0.79 ms | 5.43 ms → 5.63 ms   | 154.8 MiB → 160.6 MiB |
| Node.js | WASM   | 4           | 400      | 944.4 → 951.3   | 3.19 ms → 3.24 ms | 10.8 ms → 9.71 ms   | 152.5 MiB → 157.3 MiB |
| Node.js | WASM   | 16          | 400      | 947.2 → 929.5   | 12.8 ms → 13.7 ms | 42.5 ms → 41.4 ms   | 159.8 MiB → 158.3 MiB |
| Node.js | WASM   | 64          | 640      | 1064.9 → 1041.1 | 50.0 ms → 49.3 ms | 133.3 ms → 143.0 ms | 174.5 MiB → 179.1 MiB |
| Bun     | Native | 1           | 400      | 1546.7 → 1628.1 | 0.57 ms → 0.52 ms | 1.70 ms → 1.83 ms   | 86.3 MiB → 87.6 MiB   |
| Bun     | Native | 4           | 400      | 2656.0 → 3064.1 | 1.27 ms → 1.11 ms | 4.13 ms → 2.87 ms   | 93.4 MiB → 92.0 MiB   |
| Bun     | Native | 16          | 400      | 3181.6 → 3191.6 | 4.76 ms → 4.65 ms | 10.4 ms → 11.4 ms   | 94.6 MiB → 96.9 MiB   |
| Bun     | Native | 64          | 640      | 3555.5 → 3558.5 | 17.0 ms → 17.5 ms | 35.4 ms → 30.7 ms   | 107.2 MiB → 106.4 MiB |
| Bun     | WASM   | 1           | 400      | 944.5 → 979.6   | 0.98 ms → 0.97 ms | 3.30 ms → 3.92 ms   | 139.7 MiB → 140.8 MiB |
| Bun     | WASM   | 4           | 400      | 971.5 → 1033.2  | 3.92 ms → 3.52 ms | 9.97 ms → 10.1 ms   | 133.7 MiB → 142.2 MiB |
| Bun     | WASM   | 16          | 400      | 962.1 → 979.4   | 15.2 ms → 15.5 ms | 33.7 ms → 34.8 ms   | 139.9 MiB → 145.4 MiB |
| Bun     | WASM   | 64          | 640      | 1180.7 → 1196.1 | 47.9 ms → 48.2 ms | 101.9 ms → 101.4 ms | 153.0 MiB → 159.0 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1901.9 ms → 1919.6 ms | 1947.7 ms → 1930.9 ms | 0.53 → 0.52 | – → –       | 1.44 GiB → 1.43 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3811.5 ms → 3752.7 ms | 3818.2 ms → 3753.8 ms | 0.26 → 0.27 | – → –       | 1.73 GiB → 1.75 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1864.0 ms → 2029.0 ms | 1875.5 ms → 2061.7 ms | 0.54 → 0.49 | – → –       | 1.38 GiB → 1.39 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3895.8 ms → 3888.6 ms | 3896.1 ms → 3906.0 ms | 0.26 → 0.26 | – → –       | 1.47 GiB → 1.43 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 281.5 ms → 277.7 ms | 289.3 ms → 281.7 ms | 3.60 → 3.63 | 616.1 ms → 624.6 ms   | 294.6 MiB → 295.1 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 409.3 ms → 396.3 ms | 414.6 ms → 403.0 ms | 2.43 → 2.49 | 1167.9 ms → 1155.1 ms | 278.8 MiB → 290.7 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 268.7 ms → 272.9 ms | 274.0 ms → 280.6 ms | 3.70 → 3.73 | 444.5 ms → 436.4 ms   | 246.8 MiB → 264.3 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 380.3 ms → 367.5 ms | 384.0 ms → 375.9 ms | 2.65 → 2.75 | 766.4 ms → 804.7 ms   | 229.5 MiB → 233.7 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.54 ms → 1.46 ms | 2.80 ms → 2.83 ms | 5.12 ms → 5.15 ms | 3265.7 → 3388.6 | 159.3 MiB → 161.6 MiB |
| Node.js | WASM   | 8           | 7.66 ms → 7.72 ms | 14.8 ms → 14.6 ms | 15.5 ms → 15.3 ms | 980.8 → 989.6   | 173.1 MiB → 175.6 MiB |
| Bun     | Native | 8           | 2.07 ms → 2.04 ms | 3.34 ms → 3.21 ms | 5.08 ms → 5.08 ms | 3114.4 → 3180.6 | 96.4 MiB → 96.9 MiB   |
| Bun     | WASM   | 8           | 6.86 ms → 6.85 ms | 12.9 ms → 12.7 ms | 13.8 ms → 13.6 ms | 1117.3 → 1134.4 | 135.3 MiB → 141.0 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread          |
| ------- | ---------------- | ----------------- | ------ | --------------- |
| Node.js | Timer drift p99  | 1.54 ms → 1.46 ms | -6.6%  | -11.9% to +4.9% |
| Node.js | PDFs/s           | 3265.7 → 3388.6   | +3.7%  | -3.5% to +6.1%  |
| Node.js | CPU per PDF      | 1.01 ms → 0.99 ms | -1.6%  | -2.4% to -1.1%  |
| Node.js | CPU cores in use | 3.30 → 3.37       | +1.7%  | -4.5% to +3.6%  |
| Bun     | Timer drift p99  | 2.07 ms → 2.04 ms | -0.9%  | -4.3% to +4.3%  |
| Bun     | PDFs/s           | 3114.4 → 3180.6   | +1.8%  | +1.1% to +2.5%  |
| Bun     | CPU per PDF      | 1.02 ms → 0.99 ms | -2.2%  | -3.1% to -1.7%  |
| Bun     | CPU cores in use | 3.17 → 3.16       | -0.5%  | -1.0% to 0.0%   |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 143 / 167 ms   | 254 / 267 ms    | 225 / 230 ms     | 183 / 190 ms   |
| 100-page text report                        | 169 / 201 ms   | 348 / 371 ms    | 217 / 236 ms     | 183 / 195 ms   |
| 500-page statement                          | 188 / 201 ms   | 370 / 383 ms    | 241 / 254 ms     | 204 / 211 ms   |
| 100-page text report by pdfmake             | 200 / 209 ms   | 364 / 373 ms    | 243 / 255 ms     | 207 / 226 ms   |
| 1-page invoice, 10 Mbit/s                   | 619 / 624 ms   | 287 / 302 ms    | 787 / 793 ms     | 671 / 674 ms   |
| 100-page text report, 10 Mbit/s             | 652 / 663 ms   | 456 / 471 ms    | 974 / 980 ms     | 858 / 866 ms   |
| 500-page statement, 10 Mbit/s               | 743 / 760 ms   | 1552 / 1570 ms  | 1117 / 1120 ms   | 1002 / 1006 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1177 / 1183 ms | 780 / 802 ms    | 1424 / 1434 ms   | 1318 / 1323 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 544 / 551 ms   | –               | 705 / 710 ms     | 604 / 611 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 689 / 709 ms   | –               | 1035 / 1051 ms   | 936 / 943 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 178 / 194 ms   | 289 / 307 ms    | 261 / 274 ms     | 222 / 225 ms   |
| 500-page statement, 10 Mbit/s, second visit | 382 / 401 ms   | 1545 / 1554 ms  | 581 / 593 ms     | 542 / 558 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.9 / 5.0 ms   | 6.7 / 6.7 ms   |
| 100-page text report, 200%            | 10.8 / 11.1 ms | 9.7 / 9.9 ms   |
| 500-page statement, 100%              | 4.5 / 4.7 ms   | 6.7 / 6.8 ms   |
| 500-page statement, 200%              | 10.8 / 11.0 ms | 9.1 / 9.5 ms   |
| 100-page text report by pdfmake, 100% | 7.3 / 7.4 ms   | 11.2 / 12.0 ms |
| 100-page text report by pdfmake, 200% | 14.0 / 14.2 ms | 14.2 / 14.7 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

### Viewer projection

The tables above keep the published v1.3.3 run, so that the speed of a runner does not look like a change. Both releases of RentnerPDF opened and drew every PDF in turns on one runner. Each figure of RentnerPDF is multiplied by the ratio between the published and the re-measured v1.3.3 median of its row. Chromium, React-PDF and PDF.js keep their [published v1.3.3 figures](https://github.com/RentnerKev/RentnerPDF/actions/runs/51622609797) while their versions are the same; otherwise the factor of the row applies to them as well. The viewer samples hold what this run measured for all of them.

| Median                                         | Published v1.3.3 | Re-measured v1.3.3 | Factor | Measured candidate | Projected candidate |
| ---------------------------------------------- | ---------------- | ------------------ | ------ | ------------------ | ------------------- |
| 1-page invoice                                 | 154 ms           | 175 ms             | ×0.878 | 163 ms             | 143 ms              |
| 100-page text report                           | 183 ms           | 200 ms             | ×0.914 | 185 ms             | 169 ms              |
| 500-page statement                             | 194 ms           | 224 ms             | ×0.867 | 217 ms             | 188 ms              |
| 100-page text report by pdfmake                | 200 ms           | 218 ms             | ×0.917 | 219 ms             | 200 ms              |
| 1-page invoice, 10 Mbit/s                      | 621 ms           | 623 ms             | ×0.997 | 621 ms             | 619 ms              |
| 100-page text report, 10 Mbit/s                | 750 ms           | 752 ms             | ×0.998 | 653 ms             | 652 ms              |
| 500-page statement, 10 Mbit/s                  | 810 ms           | 823 ms             | ×0.984 | 755 ms             | 743 ms              |
| 100-page text report by pdfmake, 10 Mbit/s     | 1180 ms          | 1189 ms            | ×0.992 | 1186 ms            | 1177 ms             |
| 1-page invoice, 10 Mbit/s, preload hint        | 550 ms           | 555 ms             | ×0.991 | 549 ms             | 544 ms              |
| 500-page statement, 10 Mbit/s, preload hint    | 745 ms           | 751 ms             | ×0.992 | 694 ms             | 689 ms              |
| 1-page invoice, 10 Mbit/s, second visit        | 189 ms           | 197 ms             | ×0.959 | 185 ms             | 178 ms              |
| 500-page statement, 10 Mbit/s, second visit    | 449 ms           | 465 ms             | ×0.965 | 395 ms             | 382 ms              |
| Drawing: 100-page text report, 100%            | 4.8 ms           | 5.2 ms             | ×0.927 | 5.3 ms             | 4.9 ms              |
| Drawing: 100-page text report, 200%            | 10.8 ms          | 11.7 ms            | ×0.917 | 11.8 ms            | 10.8 ms             |
| Drawing: 500-page statement, 100%              | 4.5 ms           | 4.7 ms             | ×0.954 | 4.8 ms             | 4.5 ms              |
| Drawing: 500-page statement, 200%              | 10.5 ms          | 11.3 ms            | ×0.926 | 11.6 ms            | 10.8 ms             |
| Drawing: 100-page text report by pdfmake, 100% | 7.4 ms           | 7.7 ms             | ×0.961 | 7.6 ms             | 7.3 ms              |
| Drawing: 100-page text report by pdfmake, 200% | 13.8 ms          | 14.1 ms            | ×0.974 | 14.3 ms            | 14.0 ms             |

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.3 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.3 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.4.0, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.3 values were themselves projected onto the published v1.3.2 run. [Published v1.3.3 results](https://github.com/RentnerKev/RentnerPDF/blob/63a944a378c7b1faecd146065ba58e14b21d5b91/README.md#performance)

| Focus area                                          | Published v1.3.3         | Re-measured v1.3.3       | Factors        | Projected v1.4.0         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1846.5 docs/s, 126.4 MiB | 2348.0 docs/s, 136.7 MiB | ×0.786, ×0.925 | 1860.2 docs/s, 129.7 MiB |
| HTTP invoice server, timer drift p99                | 0.93 ms at 3839.4 PDFs/s | 1.54 ms at 3265.7 PDFs/s | ×0.605, ×1.176 | 0.87 ms at 3980.1 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 250.0 ms, 315.5 MiB      | 281.5 ms, 294.6 MiB      | ×0.888, ×1.071 | 246.6 ms, 316.1 MiB      |
| 100-page text report                                | 30.7 ms, 185.3 MiB       | 23.3 ms, 180.2 MiB       | ×1.318, ×1.028 | 31.3 ms, 186.3 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.3 (UTC) | v1.4.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6973P-C (4 available cores)        | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S13            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 52478470778 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
