# RentnerPDF v1.4.0 vs v1.3.3 benchmarks

Each measurement reads **v1.3.3 → v1.4.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.3 (`63a944a`)](https://github.com/RentnerKev/RentnerPDF/commit/63a944a378c7b1faecd146065ba58e14b21d5b91) · [v1.4.0 (`f608126`)](https://github.com/RentnerKev/RentnerPDF/commit/f608126de281a667d4119b909742243f1b5e8ae1) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/52516099063) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.3 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.27 ms → 0.27 ms | 0.45 ms → 0.46 ms | 8250.6 → 7921.3   | 186.8 ms → 193.8 ms | 124.0 MiB → 123.4 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.31 ms → 0.32 ms | 0.37 ms → 0.38 ms | 5837.0 → 5510.2   | 252.8 ms → 255.7 ms | 142.2 MiB → 148.0 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.15 ms → 0.15 ms | 0.18 ms → 0.18 ms | 12123.2 → 11556.5 | 47.2 ms → 47.8 ms   | 72.8 MiB → 73.8 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.17 ms → 0.17 ms | 0.22 ms → 0.22 ms | 8966.8 → 8229.2   | 95.4 ms → 98.9 ms   | 112.1 MiB → 118.1 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.05 ms → 1.05 ms | 1.26 ms → 1.23 ms | 1213.4 → 1225.7 | 194.1 ms → 193.1 ms | 141.8 MiB → 142.2 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.33 ms → 1.32 ms | 1.81 ms → 1.78 ms | 903.1 → 942.1   | 286.5 ms → 298.8 ms | 181.1 MiB → 182.2 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.77 ms → 0.76 ms | 0.84 ms → 0.86 ms | 1429.7 → 1529.7 | 51.6 ms → 52.1 ms   | 92.4 MiB → 93.3 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.95 ms → 0.93 ms | 1.36 ms → 1.36 ms | 1094.9 → 1209.5 | 112.4 ms → 117.2 ms | 137.0 MiB → 140.3 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 29.3 ms → 29.9 ms | 30.7 ms → 31.1 ms | 34.5 → 33.9 | 227.8 ms → 235.3 ms | 182.1 MiB → 181.1 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 60.8 ms → 61.2 ms | 63.8 ms → 63.5 ms | 16.6 → 16.5 | 389.8 ms → 396.4 ms | 204.8 MiB → 221.3 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 29.0 ms → 29.6 ms | 30.1 ms → 32.3 ms | 34.7 → 33.8 | 85.0 ms → 90.1 ms   | 121.9 MiB → 122.6 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 62.4 ms → 64.1 ms | 69.2 ms → 68.4 ms | 16.1 → 15.8 | 234.6 ms → 242.9 ms | 177.4 MiB → 179.4 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 97.2 ms → 96.4 ms   | 99.4 ms → 99.5 ms   | 10.6 → 10.6 | 365.1 ms → 366.5 ms | 198.3 MiB → 202.3 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 148.6 ms → 145.3 ms | 152.0 ms → 150.5 ms | 6.80 → 7.13 | 629.2 ms → 631.6 ms | 215.7 MiB → 221.4 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 94.1 ms → 92.1 ms   | 95.8 ms → 93.3 ms   | 10.8 → 10.8 | 193.1 ms → 205.7 ms | 148.4 MiB → 149.0 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 136.6 ms → 132.7 ms | 145.5 ms → 136.3 ms | 7.32 → 7.51 | 463.2 ms → 476.6 ms | 164.9 MiB → 166.9 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.53 ms → 1.60 ms | 1.86 ms → 1.95 ms | 719.1 → 667.2 | 208.8 ms → 209.7 ms | 185.8 MiB → 190.9 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.17 ms → 2.33 ms | 3.05 ms → 3.25 ms | 490.7 → 486.9 | 323.7 ms → 328.4 ms | 224.1 MiB → 204.7 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.50 ms → 1.47 ms | 1.63 ms → 1.65 ms | 818.8 → 814.3 | 63.1 ms → 63.4 ms   | 108.0 MiB → 117.8 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.10 ms → 2.35 ms | 3.01 ms → 3.51 ms | 556.2 → 500.7 | 148.4 ms → 151.6 ms | 159.5 MiB → 165.5 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.62 ms → 0.62 ms | 0.69 ms → 0.67 ms | 3796.1 → 3568.5 | 151.5 ms → 154.4 ms | 125.3 MiB → 126.5 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.68 ms → 0.66 ms | 0.87 ms → 0.88 ms | 2108.8 → 2185.1 | 202.9 ms → 210.4 ms | 147.8 MiB → 155.5 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.36 ms → 0.37 ms | 0.43 ms → 0.43 ms | 3642.6 → 4207.9 | 40.6 ms → 41.8 ms   | 80.5 MiB → 81.3 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.49 ms → 0.50 ms | 0.66 ms → 0.66 ms | 2893.0 → 2632.3 | 84.0 ms → 84.6 ms   | 121.6 MiB → 124.4 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.56 ms → 0.55 ms | 0.66 ms → 0.70 ms | 2818.2 → 3041.6 | 154.0 ms → 151.9 ms | 134.7 MiB → 137.3 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.69 ms → 0.68 ms | 1.00 ms → 0.91 ms | 2231.1 → 2097.3 | 225.8 ms → 227.0 ms | 168.3 MiB → 172.4 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.34 ms → 0.35 ms | 0.41 ms → 0.41 ms | 4407.2 → 4276.0 | 40.5 ms → 43.6 ms   | 87.8 MiB → 92.5 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.44 ms → 0.45 ms | 0.61 ms → 0.65 ms | 3315.9 → 3100.2 | 90.4 ms → 91.5 ms   | 131.9 MiB → 135.8 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 810.0 → 814.7   | 1.43 ms → 1.41 ms | 115.9 MiB → 117.2 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1343.8 → 1364.8 | 1.53 ms → 1.51 ms | 118.5 MiB → 118.9 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1789.5 → 1806.8 | 1.74 ms → 1.73 ms | 120.3 MiB → 121.3 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 2052.4 → 2074.7 | 1.81 ms → 1.77 ms | 136.9 MiB → 121.1 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 2105.9 → 2141.7 | 1.83 ms → 1.78 ms | 131.2 MiB → 120.1 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1918.6 → 1930.1 | 1.64 ms → 1.62 ms | 137.9 MiB → 138.3 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 559.9 → 557.1   | 2.66 ms → 2.69 ms | 187.9 MiB → 184.3 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 963.4 → 947.6   | 2.83 ms → 2.99 ms | 239.1 MiB → 230.5 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 1128.6 → 1079.8 | 3.54 ms → 3.70 ms | 329.3 MiB → 335.1 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 973.5 → 1066.3  | 4.10 ms → 3.74 ms | 495.2 MiB → 500.7 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 1037.1 → 900.9  | 3.84 ms → 4.43 ms | 910.4 MiB → 924.9 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1569.5 → 1580.7 | 2.54 ms → 2.52 ms | 344.4 MiB → 339.2 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 792.7 → 858.0   | 1.51 ms → 1.43 ms | 91.1 MiB → 90.7 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1340.3 → 1411.9 | 1.60 ms → 1.56 ms | 90.5 MiB → 90.0 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1861.8 → 1804.8 | 1.78 ms → 1.78 ms | 90.5 MiB → 92.5 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 2057.1 → 2030.0 | 1.84 ms → 1.85 ms | 94.8 MiB → 95.9 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 2119.8 → 2086.4 | 1.83 ms → 1.86 ms | 98.7 MiB → 101.0 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 2016.5 → 2021.7 | 1.60 ms → 1.59 ms | 107.8 MiB → 107.3 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 581.2 → 589.5   | 2.77 ms → 2.79 ms | 144.1 MiB → 148.4 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 802.6 → 787.2   | 4.22 ms → 4.38 ms | 210.4 MiB → 214.7 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 750.6 → 766.4   | 5.25 ms → 5.16 ms | 311.4 MiB → 314.0 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 688.0 → 717.1   | 5.70 ms → 5.50 ms | 478.4 MiB → 504.6 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 508.6 → 419.0   | 7.76 ms → 9.31 ms | 754.0 MiB → 793.6 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1373.8 → 1368.0 | 2.89 ms → 2.90 ms | 349.5 MiB → 353.8 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 1918.6 → 1930.1       | +0.6%  | +0.4% to +1.3% |
| Node.js | CPU per invoice  | 1.64 ms → 1.62 ms     | -1.0%  | -1.5% to -0.8% |
| Node.js | CPU cores in use | 3.14 → 3.13           | -0.4%  | -1.1% to +0.2% |
| Node.js | Peak RSS         | 137.9 MiB → 138.3 MiB | +0.7%  | -4.8% to +4.3% |
| Bun     | Docs/s           | 2016.5 → 2021.7       | +0.2%  | -0.2% to +1.6% |
| Bun     | CPU per invoice  | 1.60 ms → 1.59 ms     | -1.1%  | -1.7% to -0.7% |
| Bun     | CPU cores in use | 3.23 → 3.21           | -0.8%  | -1.3% to -0.1% |
| Bun     | Peak RSS         | 107.8 MiB → 107.3 MiB | 0.0%   | -2.8% to +1.4% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice               | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | --------------- | ----------------- | ----------------------------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 451.1 → 447.9   | 0.56× → 0.55×   | 2.54 ms → 2.56 ms | +1.12 ms (+78 %) → +1.15 ms (+82 %) | 218.6 MiB → 222.3 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1007.7 → 1017.5 | 0.56× → 0.56×   | 2.96 ms → 2.97 ms | +1.22 ms (+70 %) → +1.24 ms (+71 %) | 230.2 MiB → 233.3 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 363.8 → 360.8   | 0.65× → 0.65×   | 3.75 ms → 3.82 ms | +1.09 ms (+41 %) → +1.14 ms (+42 %) | 305.1 MiB → 273.5 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 796.2 → 766.4   | 0.71× → 0.71×   | 4.99 ms → 5.19 ms | +1.46 ms (+41 %) → +1.50 ms (+40 %) | 430.8 MiB → 455.4 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 485.5 → 484.6   | 0.61× → 0.56×   | 2.44 ms → 2.45 ms | +0.92 ms (+61 %) → +1.02 ms (+72 %) | 100.5 MiB → 98.5 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 1049.5 → 1046.2 | 0.56× → 0.58×   | 2.93 ms → 2.94 ms | +1.14 ms (+64 %) → +1.16 ms (+65 %) | 114.3 MiB → 112.1 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 382.5 → 384.2   | 0.66× → 0.65×   | 3.84 ms → 3.88 ms | +1.07 ms (+39 %) → +1.09 ms (+39 %) | 156.6 MiB → 159.8 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 540.8 → 518.9   | 0.72× → 0.68×   | 7.32 ms → 7.61 ms | +2.07 ms (+39 %) → +2.44 ms (+47 %) | 340.6 MiB → 353.5 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1318.4 → 1355.9 | 0.71 ms → 0.73 ms | 1.17 ms → 1.04 ms   | 111.5 MiB → 113.9 MiB |
| Node.js | Native | 4           | 400      | 2696.4 → 2798.4 | 1.33 ms → 1.30 ms | 3.49 ms → 2.78 ms   | 115.4 MiB → 116.8 MiB |
| Node.js | Native | 16          | 400      | 3184.7 → 3305.7 | 4.66 ms → 4.78 ms | 10.4 ms → 9.08 ms   | 117.2 MiB → 116.8 MiB |
| Node.js | Native | 64          | 640      | 3383.1 → 3481.3 | 16.5 ms → 17.0 ms | 35.6 ms → 27.1 ms   | 135.2 MiB → 135.9 MiB |
| Node.js | WASM   | 1           | 400      | 798.6 → 789.1   | 0.98 ms → 0.97 ms | 5.75 ms → 5.67 ms   | 151.7 MiB → 156.6 MiB |
| Node.js | WASM   | 4           | 400      | 827.8 → 800.8   | 3.88 ms → 3.86 ms | 11.3 ms → 10.8 ms   | 151.7 MiB → 149.3 MiB |
| Node.js | WASM   | 16          | 400      | 831.3 → 818.0   | 15.7 ms → 15.6 ms | 43.5 ms → 42.2 ms   | 152.1 MiB → 160.1 MiB |
| Node.js | WASM   | 64          | 640      | 903.2 → 899.6   | 60.7 ms → 62.1 ms | 140.6 ms → 145.3 ms | 166.5 MiB → 177.8 MiB |
| Bun     | Native | 1           | 400      | 1195.0 → 1285.9 | 0.71 ms → 0.71 ms | 2.47 ms → 1.77 ms   | 85.4 MiB → 87.2 MiB   |
| Bun     | Native | 4           | 400      | 2474.7 → 2548.6 | 1.38 ms → 1.36 ms | 4.24 ms → 3.91 ms   | 91.2 MiB → 92.8 MiB   |
| Bun     | Native | 16          | 400      | 2919.1 → 3000.7 | 5.00 ms → 5.05 ms | 10.3 ms → 10.5 ms   | 91.6 MiB → 94.5 MiB   |
| Bun     | Native | 64          | 640      | 3303.7 → 3207.1 | 17.9 ms → 18.9 ms | 28.2 ms → 35.4 ms   | 103.2 MiB → 107.0 MiB |
| Bun     | WASM   | 1           | 400      | 918.2 → 852.5   | 0.88 ms → 0.91 ms | 3.07 ms → 4.23 ms   | 138.3 MiB → 136.6 MiB |
| Bun     | WASM   | 4           | 400      | 881.7 → 913.5   | 3.62 ms → 3.65 ms | 11.6 ms → 8.42 ms   | 135.1 MiB → 141.4 MiB |
| Bun     | WASM   | 16          | 400      | 903.0 → 889.7   | 15.6 ms → 15.8 ms | 34.2 ms → 34.2 ms   | 135.3 MiB → 146.5 MiB |
| Bun     | WASM   | 64          | 640      | 992.7 → 997.6   | 59.2 ms → 59.1 ms | 105.9 ms → 107.8 ms | 146.2 MiB → 151.8 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1633.6 ms → 1632.9 ms | 1653.4 ms → 1645.2 ms | 0.61 → 0.61 | – → –       | 1.45 GiB → 1.45 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3012.5 ms → 2975.9 ms | 3019.0 ms → 2979.7 ms | 0.33 → 0.34 | – → –       | 1.72 GiB → 1.72 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1578.6 ms → 1598.9 ms | 1585.0 ms → 1600.4 ms | 0.63 → 0.63 | – → –       | 1.33 GiB → 1.34 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3022.9 ms → 3043.1 ms | 3030.5 ms → 3049.6 ms | 0.33 → 0.33 | – → –       | 1.54 GiB → 1.53 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median           | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | --------------------- | --------------------- | ----------------- |
| Node.js | Native | 275.5 ms → 274.1 ms | 281.5 ms → 279.5 ms | 3.56 → 3.66 | 621.3 ms → 623.8 ms   | 295.2 MiB → 297.7 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 407.2 ms → 395.4 ms | 418.8 ms → 396.7 ms | 2.45 → 2.51 | 1163.4 ms → 1165.7 ms | 281.9 MiB → 280.4 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 269.7 ms → 266.0 ms | 291.7 ms → 271.9 ms | 3.72 → 3.79 | 428.4 ms → 437.8 ms   | 271.8 MiB → 267.7 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 377.8 ms → 368.9 ms | 381.2 ms → 385.6 ms | 2.67 → 2.74 | 788.1 ms → 808.0 ms   | 230.0 MiB → 233.8 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.18 ms → 1.17 ms | 2.42 ms → 2.45 ms | 4.25 ms → 3.83 ms | 4231.6 → 4217.6 | 158.1 MiB → 160.8 MiB |
| Node.js | WASM   | 8           | 6.74 ms → 5.68 ms | 10.7 ms → 10.3 ms | 11.7 ms → 11.5 ms | 1318.5 → 1339.5 | 166.8 MiB → 171.6 MiB |
| Bun     | Native | 8           | 2.54 ms → 2.51 ms | 4.02 ms → 4.02 ms | 4.80 ms → 4.80 ms | 3317.9 → 3435.7 | 96.5 MiB → 97.0 MiB   |
| Bun     | WASM   | 8           | 5.38 ms → 5.00 ms | 9.81 ms → 9.78 ms | 10.0 ms → 9.38 ms | 1542.9 → 1666.6 | 141.2 MiB → 143.4 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread         |
| ------- | ---------------- | ----------------- | ------ | -------------- |
| Node.js | Timer drift p99  | 1.18 ms → 1.17 ms | -0.5%  | -5.2% to +3.4% |
| Node.js | PDFs/s           | 4231.6 → 4217.6   | +0.6%  | -1.9% to +3.1% |
| Node.js | CPU per PDF      | 0.76 ms → 0.73 ms | -4.1%  | -5.1% to -3.1% |
| Node.js | CPU cores in use | 3.19 → 3.07       | -3.8%  | -4.9% to -2.0% |
| Bun     | Timer drift p99  | 2.54 ms → 2.51 ms | -1.3%  | -7.9% to +1.7% |
| Bun     | PDFs/s           | 3317.9 → 3435.7   | +3.1%  | -1.0% to +5.3% |
| Bun     | CPU per PDF      | 0.85 ms → 0.82 ms | -3.2%  | -5.5% to +0.1% |
| Bun     | CPU cores in use | 2.83 → 2.82       | -0.5%  | -0.9% to +0.9% |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 152 / 182 ms   | 254 / 267 ms    | 225 / 230 ms     | 183 / 190 ms   |
| 100-page text report                        | 173 / 187 ms   | 348 / 371 ms    | 217 / 236 ms     | 183 / 195 ms   |
| 500-page statement                          | 192 / 206 ms   | 370 / 383 ms    | 241 / 254 ms     | 204 / 211 ms   |
| 100-page text report by pdfmake             | 181 / 205 ms   | 364 / 373 ms    | 243 / 255 ms     | 207 / 226 ms   |
| 1-page invoice, 10 Mbit/s                   | 613 / 624 ms   | 287 / 302 ms    | 787 / 793 ms     | 671 / 674 ms   |
| 100-page text report, 10 Mbit/s             | 660 / 685 ms   | 456 / 471 ms    | 974 / 980 ms     | 858 / 866 ms   |
| 500-page statement, 10 Mbit/s               | 750 / 773 ms   | 1552 / 1570 ms  | 1117 / 1120 ms   | 1002 / 1006 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1164 / 1180 ms | 780 / 802 ms    | 1424 / 1434 ms   | 1318 / 1323 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 552 / 556 ms   | –               | 705 / 710 ms     | 604 / 611 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 679 / 701 ms   | –               | 1035 / 1051 ms   | 936 / 943 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 179 / 188 ms   | 289 / 307 ms    | 261 / 274 ms     | 222 / 225 ms   |
| 500-page statement, 10 Mbit/s, second visit | 394 / 409 ms   | 1545 / 1554 ms  | 581 / 593 ms     | 542 / 558 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.9 / 5.2 ms   | 6.7 / 6.7 ms   |
| 100-page text report, 200%            | 11.0 / 11.5 ms | 9.7 / 9.9 ms   |
| 500-page statement, 100%              | 4.6 / 4.8 ms   | 6.7 / 6.8 ms   |
| 500-page statement, 200%              | 10.6 / 11.5 ms | 9.1 / 9.5 ms   |
| 100-page text report by pdfmake, 100% | 7.3 / 7.9 ms   | 11.2 / 12.0 ms |
| 100-page text report by pdfmake, 200% | 13.9 / 14.4 ms | 14.2 / 14.7 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

### Viewer projection

The tables above keep the published v1.3.3 run, so that the speed of a runner does not look like a change. Both releases of RentnerPDF opened and drew every PDF in turns on one runner. Each figure of RentnerPDF is multiplied by the ratio between the published and the re-measured v1.3.3 median of its row. Chromium, React-PDF and PDF.js keep their [published v1.3.3 figures](https://github.com/RentnerKev/RentnerPDF/actions/runs/51622609797) while their versions are the same; otherwise the factor of the row applies to them as well. The viewer samples hold what this run measured for all of them.

| Median                                         | Published v1.3.3 | Re-measured v1.3.3 | Factor | Measured candidate | Projected candidate |
| ---------------------------------------------- | ---------------- | ------------------ | ------ | ------------------ | ------------------- |
| 1-page invoice                                 | 154 ms           | 153 ms             | ×1.008 | 151 ms             | 152 ms              |
| 100-page text report                           | 183 ms           | 188 ms             | ×0.975 | 178 ms             | 173 ms              |
| 500-page statement                             | 194 ms           | 191 ms             | ×1.018 | 189 ms             | 192 ms              |
| 100-page text report by pdfmake                | 200 ms           | 201 ms             | ×0.994 | 182 ms             | 181 ms              |
| 1-page invoice, 10 Mbit/s                      | 621 ms           | 609 ms             | ×1.020 | 601 ms             | 613 ms              |
| 100-page text report, 10 Mbit/s                | 750 ms           | 727 ms             | ×1.032 | 640 ms             | 660 ms              |
| 500-page statement, 10 Mbit/s                  | 810 ms           | 798 ms             | ×1.014 | 739 ms             | 750 ms              |
| 100-page text report by pdfmake, 10 Mbit/s     | 1180 ms          | 1174 ms            | ×1.005 | 1158 ms            | 1164 ms             |
| 1-page invoice, 10 Mbit/s, preload hint        | 550 ms           | 540 ms             | ×1.019 | 542 ms             | 552 ms              |
| 500-page statement, 10 Mbit/s, preload hint    | 745 ms           | 739 ms             | ×1.008 | 673 ms             | 679 ms              |
| 1-page invoice, 10 Mbit/s, second visit        | 189 ms           | 176 ms             | ×1.072 | 167 ms             | 179 ms              |
| 500-page statement, 10 Mbit/s, second visit    | 449 ms           | 444 ms             | ×1.012 | 389 ms             | 394 ms              |
| Drawing: 100-page text report, 100%            | 4.8 ms           | 4.5 ms             | ×1.087 | 4.5 ms             | 4.9 ms              |
| Drawing: 100-page text report, 200%            | 10.8 ms          | 10.0 ms            | ×1.075 | 10.3 ms            | 11.0 ms             |
| Drawing: 500-page statement, 100%              | 4.5 ms           | 4.1 ms             | ×1.108 | 4.1 ms             | 4.6 ms              |
| Drawing: 500-page statement, 200%              | 10.5 ms          | 9.9 ms             | ×1.063 | 10.0 ms            | 10.6 ms             |
| Drawing: 100-page text report by pdfmake, 100% | 7.4 ms           | 6.3 ms             | ×1.175 | 6.2 ms             | 7.3 ms              |
| Drawing: 100-page text report by pdfmake, 200% | 13.8 ms          | 12.2 ms            | ×1.128 | 12.3 ms            | 13.9 ms             |

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.3 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.3 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.4.0, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.3 values were themselves projected onto the published v1.3.2 run. [Published v1.3.3 results](https://github.com/RentnerKev/RentnerPDF/blob/63a944a378c7b1faecd146065ba58e14b21d5b91/README.md#performance)

| Focus area                                          | Published v1.3.3         | Re-measured v1.3.3       | Factors        | Projected v1.4.0         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1846.5 docs/s, 126.4 MiB | 1918.6 docs/s, 137.9 MiB | ×0.962, ×0.917 | 1858.2 docs/s, 127.4 MiB |
| HTTP invoice server, timer drift p99                | 0.93 ms at 3839.4 PDFs/s | 1.18 ms at 4231.6 PDFs/s | ×0.791, ×0.907 | 0.93 ms at 3861.5 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 250.0 ms, 315.5 MiB      | 275.5 ms, 295.2 MiB      | ×0.907, ×1.069 | 248.6 ms, 318.2 MiB      |
| 100-page text report                                | 30.7 ms, 185.3 MiB       | 29.3 ms, 182.1 MiB       | ×1.049, ×1.017 | 31.4 ms, 184.2 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.3 (UTC) | v1.4.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S4             | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S11            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-29   | 2026-12-29   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 52516099063 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
