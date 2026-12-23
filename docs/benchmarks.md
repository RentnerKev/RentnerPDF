# RentnerPDF v1.3.3 vs v1.3.2 benchmarks

Each measurement reads **v1.3.2 → v1.3.3**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.2 (`d4e9c7d`)](https://github.com/RentnerKev/RentnerPDF/commit/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf) · [v1.3.3 (`f7405ad`)](https://github.com/RentnerKev/RentnerPDF/commit/f7405add9095f6893033591e149945b021d722bb) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/51429000702) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.2 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.33 ms → 0.33 ms | 0.65 ms → 0.61 ms | 10376.3 → 11681.2 | 196.3 ms → 173.8 ms | 123.6 MiB → 123.8 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.37 ms → 0.37 ms | 0.46 ms → 0.44 ms | 8412.8 → 7548.3   | 234.3 ms → 235.0 ms | 142.4 MiB → 145.7 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.19 ms → 0.20 ms | 0.24 ms → 0.25 ms | 13567.4 → 12256.1 | 41.0 ms → 47.8 ms   | 72.8 MiB → 72.4 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.22 ms → 0.22 ms | 0.31 ms → 0.30 ms | 7543.3 → 8508.0   | 84.1 ms → 87.7 ms   | 112.1 MiB → 115.5 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.26 ms → 1.10 ms | 1.79 ms → 1.46 ms | 1158.4 → 1268.6 | 172.0 ms → 178.7 ms | 142.3 MiB → 140.5 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.35 ms → 1.30 ms | 1.69 ms → 1.72 ms | 949.3 → 935.3   | 266.7 ms → 271.4 ms | 177.4 MiB → 177.0 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.84 ms → 0.80 ms | 1.08 ms → 0.96 ms | 1237.3 → 1474.6 | 61.1 ms → 47.3 ms   | 94.8 MiB → 93.1 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.95 ms → 0.98 ms | 1.32 ms → 1.36 ms | 1165.3 → 1139.9 | 100.3 ms → 110.7 ms | 134.7 MiB → 136.3 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 25.1 ms → 25.1 ms | 26.2 ms → 26.4 ms | 40.1 → 39.4 | 205.8 ms → 223.8 ms | 176.3 MiB → 181.4 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 54.4 ms → 54.5 ms | 57.9 ms → 60.5 ms | 18.0 → 17.9 | 357.5 ms → 365.2 ms | 222.2 MiB → 210.0 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 25.2 ms → 25.3 ms | 27.8 ms → 28.1 ms | 38.0 → 39.6 | 77.9 ms → 78.8 ms   | 118.8 MiB → 122.0 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 56.0 ms → 55.8 ms | 61.7 ms → 66.1 ms | 17.6 → 17.3 | 209.7 ms → 215.2 ms | 178.4 MiB → 177.5 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 95.7 ms → 98.3 ms   | 107.7 ms → 108.4 ms | 9.34 → 10.3 | 343.9 ms → 325.3 ms | 202.9 MiB → 204.1 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 135.8 ms → 134.0 ms | 139.8 ms → 139.9 ms | 7.34 → 7.60 | 537.2 ms → 534.9 ms | 210.1 MiB → 208.1 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 92.1 ms → 94.6 ms   | 106.1 ms → 105.6 ms | 10.9 → 9.56 | 172.9 ms → 202.8 ms | 153.1 MiB → 148.5 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 122.6 ms → 122.2 ms | 126.7 ms → 126.5 ms | 8.20 → 8.11 | 395.8 ms → 396.6 ms | 160.6 MiB → 161.3 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.65 ms → 1.64 ms | 1.92 ms → 1.93 ms | 534.1 → 613.3 | 198.5 ms → 188.1 ms | 188.4 MiB → 190.7 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.31 ms → 2.21 ms | 3.03 ms → 2.87 ms | 482.6 → 471.8 | 291.6 ms → 299.3 ms | 225.7 MiB → 222.6 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.87 ms → 2.47 ms | 2.65 ms → 2.78 ms | 537.7 → 440.1 | 57.7 ms → 58.3 ms   | 110.6 MiB → 109.7 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.29 ms → 2.11 ms | 3.02 ms → 2.74 ms | 525.0 → 510.0 | 146.8 ms → 131.9 ms | 169.1 MiB → 166.1 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.14 ms → 1.19 ms | 1.43 ms → 1.42 ms | 1734.0 → 1711.1 | 266.1 ms → 239.3 ms | 124.7 MiB → 125.4 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 1.22 ms → 1.27 ms | 1.62 ms → 1.69 ms | 1175.2 → 1159.2 | 328.4 ms → 328.7 ms | 152.3 MiB → 151.9 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.66 ms → 0.67 ms | 0.76 ms → 0.76 ms | 1892.1 → 1963.2 | 64.9 ms → 60.8 ms   | 78.2 MiB → 78.5 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.88 ms → 0.89 ms | 1.27 ms → 1.24 ms | 1346.9 → 1367.3 | 127.4 ms → 132.2 ms | 119.4 MiB → 118.5 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 1.07 ms → 1.12 ms | 1.27 ms → 1.57 ms | 1654.8 → 1545.9 | 230.1 ms → 235.0 ms | 133.7 MiB → 135.9 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 1.21 ms → 1.22 ms | 1.70 ms → 1.72 ms | 1204.0 → 1177.4 | 336.2 ms → 345.9 ms | 160.4 MiB → 167.8 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.63 ms → 0.68 ms | 0.75 ms → 0.89 ms | 2474.4 → 2024.1 | 62.1 ms → 73.5 ms   | 86.5 MiB → 89.7 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.79 ms → 0.80 ms | 1.24 ms → 1.29 ms | 1632.7 → 1585.9 | 139.9 ms → 139.8 ms | 132.4 MiB → 128.4 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 725.9 → 712.2   | 1.62 ms → 1.65 ms | 116.0 MiB → 116.1 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1175.5 → 1108.5 | 1.76 ms → 1.89 ms | 116.0 MiB → 117.2 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1522.0 → 1513.7 | 2.08 ms → 2.09 ms | 119.6 MiB → 119.8 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1748.8 → 1726.6 | 2.14 ms → 2.16 ms | 119.8 MiB → 120.5 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1817.4 → 1793.4 | 2.13 ms → 2.17 ms | 120.0 MiB → 120.9 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1652.0 → 1627.5 | 1.92 ms → 1.94 ms | 135.8 MiB → 136.1 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 484.9 → 480.8   | 3.05 ms → 3.10 ms | 187.7 MiB → 190.3 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 829.2 → 827.1   | 3.28 ms → 3.32 ms | 222.8 MiB → 241.8 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 936.5 → 949.5   | 4.25 ms → 4.20 ms | 329.2 MiB → 320.6 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 896.1 → 816.0   | 4.44 ms → 4.88 ms | 502.2 MiB → 499.7 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 861.4 → 815.8   | 4.63 ms → 4.89 ms | 797.9 MiB → 807.3 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1325.7 → 1308.3 | 3.00 ms → 3.02 ms | 346.2 MiB → 350.8 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 688.6 → 696.1   | 1.78 ms → 1.77 ms | 86.3 MiB → 85.9 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1168.5 → 1163.4 | 1.84 ms → 1.90 ms | 91.6 MiB → 89.8 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1538.4 → 1550.3 | 2.13 ms → 2.15 ms | 93.6 MiB → 92.0 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1718.5 → 1729.8 | 2.22 ms → 2.21 ms | 96.4 MiB → 94.6 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 1753.0 → 1727.7 | 2.18 ms → 2.22 ms | 101.1 MiB → 97.0 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1457.5 → 1710.8 | 1.91 ms → 1.90 ms | 108.0 MiB → 106.6 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 518.1 → 512.6   | 3.17 ms → 3.22 ms | 147.5 MiB → 146.4 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 693.1 → 679.9   | 4.84 ms → 5.00 ms | 204.4 MiB → 208.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 654.8 → 620.0   | 6.02 ms → 6.24 ms | 305.5 MiB → 304.3 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 601.9 → 583.5   | 6.57 ms → 6.76 ms | 485.9 MiB → 480.4 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 394.5 → 401.2   | 10.0 ms → 9.85 ms | 746.5 MiB → 763.4 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1154.9 → 1139.5 | 3.44 ms → 3.44 ms | 343.5 MiB → 351.3 MiB |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s        | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | ------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 238.2 → 398.9 | 0.33× → 0.56×   | 4.63 ms → 2.96 ms | +3.00 ms (+185 %) → +1.31 ms (+79 %) | 220.0 MiB → 221.0 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 389.0 → 854.8 | 0.26× → 0.56×   | 4.69 ms → 3.53 ms | +2.61 ms (+125 %) → +1.44 ms (+69 %) | 261.6 MiB → 220.6 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 225.1 → 315.3 | 0.46× → 0.66×   | 5.57 ms → 4.37 ms | +2.53 ms (+83 %) → +1.27 ms (+41 %)  | 308.0 MiB → 301.3 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 486.1 → 646.1 | 0.52× → 0.68×   | 8.18 ms → 6.14 ms | +3.93 ms (+92 %) → +1.95 ms (+46 %)  | 435.6 MiB → 419.4 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 277.0 → 427.3 | 0.40× → 0.61×   | 4.08 ms → 2.83 ms | +2.29 ms (+128 %) → +1.06 ms (+60 %) | 98.2 MiB → 103.7 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 402.0 → 894.4 | 0.26× → 0.58×   | 4.65 ms → 3.48 ms | +2.52 ms (+119 %) → +1.33 ms (+62 %) | 109.5 MiB → 114.0 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 233.8 → 333.7 | 0.45× → 0.65×   | 5.66 ms → 4.42 ms | +2.50 ms (+79 %) → +1.21 ms (+37 %)  | 151.4 MiB → 157.0 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 344.4 → 445.2 | 0.53× → 0.72×   | 11.5 ms → 8.84 ms | +5.49 ms (+91 %) → +2.59 ms (+42 %)  | 337.4 MiB → 333.4 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1236.9 → 1179.0 | 0.75 ms → 0.83 ms | 1.19 ms → 1.32 ms   | 111.2 MiB → 112.5 MiB |
| Node.js | Native | 4           | 400      | 2294.8 → 2259.4 | 1.60 ms → 1.60 ms | 3.91 ms → 3.90 ms   | 116.8 MiB → 116.2 MiB |
| Node.js | Native | 16          | 400      | 2804.3 → 2632.8 | 5.46 ms → 5.53 ms | 10.4 ms → 11.8 ms   | 117.0 MiB → 117.3 MiB |
| Node.js | Native | 64          | 640      | 2893.5 → 2856.7 | 20.1 ms → 20.2 ms | 37.5 ms → 48.0 ms   | 134.7 MiB → 135.3 MiB |
| Node.js | WASM   | 1           | 400      | 698.9 → 702.0   | 1.13 ms → 1.11 ms | 3.28 ms → 3.37 ms   | 153.9 MiB → 155.4 MiB |
| Node.js | WASM   | 4           | 400      | 725.9 → 696.7   | 4.51 ms → 4.72 ms | 13.4 ms → 25.3 ms   | 159.3 MiB → 157.4 MiB |
| Node.js | WASM   | 16          | 400      | 799.0 → 704.0   | 17.4 ms → 18.7 ms | 36.3 ms → 53.2 ms   | 154.3 MiB → 160.0 MiB |
| Node.js | WASM   | 64          | 640      | 781.9 → 769.8   | 69.2 ms → 73.8 ms | 156.0 ms → 165.3 ms | 183.3 MiB → 175.3 MiB |
| Bun     | Native | 1           | 400      | 1106.1 → 1085.0 | 0.78 ms → 0.85 ms | 2.69 ms → 1.94 ms   | 83.8 MiB → 86.2 MiB   |
| Bun     | Native | 4           | 400      | 2151.2 → 2129.0 | 1.57 ms → 1.67 ms | 5.38 ms → 4.55 ms   | 88.5 MiB → 87.8 MiB   |
| Bun     | Native | 16          | 400      | 2326.5 → 2292.3 | 6.40 ms → 6.35 ms | 12.6 ms → 15.3 ms   | 93.1 MiB → 95.4 MiB   |
| Bun     | Native | 64          | 640      | 2764.7 → 2663.3 | 21.2 ms → 20.4 ms | 37.4 ms → 41.3 ms   | 102.3 MiB → 104.5 MiB |
| Bun     | WASM   | 1           | 400      | 754.8 → 744.7   | 1.03 ms → 1.05 ms | 3.92 ms → 4.04 ms   | 137.2 MiB → 135.7 MiB |
| Bun     | WASM   | 4           | 400      | 767.9 → 762.5   | 4.17 ms → 4.34 ms | 13.8 ms → 13.4 ms   | 136.7 MiB → 136.3 MiB |
| Bun     | WASM   | 16          | 400      | 801.3 → 782.0   | 16.4 ms → 17.8 ms | 37.3 ms → 34.8 ms   | 138.9 MiB → 137.7 MiB |
| Bun     | WASM   | 64          | 640      | 868.0 → 841.5   | 63.3 ms → 70.0 ms | 133.7 ms → 126.3 ms | 143.0 MiB → 147.0 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1718.1 ms → 1650.9 ms | 1816.5 ms → 1703.5 ms | 0.58 → 0.61 | – → –       | 1.47 GiB → 1.44 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3133.9 ms → 3151.6 ms | 3135.7 ms → 3154.0 ms | 0.32 → 0.32 | – → –       | 1.69 GiB → 1.71 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1582.3 ms → 1630.3 ms | 1604.0 ms → 1642.4 ms | 0.63 → 0.61 | – → –       | 1.32 GiB → 1.34 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3230.5 ms → 3256.8 ms | 3250.8 ms → 3292.9 ms | 0.31 → 0.31 | – → –       | 1.52 GiB → 1.44 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 183.9 ms → 189.5 ms | 191.4 ms → 194.5 ms | 5.38 → 5.34 | 429.8 ms → 421.5 ms | 313.5 MiB → 292.0 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 258.8 ms → 269.3 ms | 267.7 ms → 275.5 ms | 3.92 → 3.63 | 783.5 ms → 800.2 ms | 275.7 MiB → 282.9 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 183.9 ms → 184.1 ms | 216.1 ms → 190.4 ms | 4.90 → 5.45 | 287.8 ms → 314.0 ms | 267.5 MiB → 243.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 244.7 ms → 249.9 ms | 255.8 ms → 263.0 ms | 4.14 → 4.01 | 546.0 ms → 580.6 ms | 231.3 MiB → 231.1 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 2.74 ms → 2.03 ms | 4.77 ms → 3.62 ms | 8.00 ms → 6.78 ms | 2027.4 → 2294.7 | 148.8 MiB → 160.5 MiB |
| Node.js | WASM   | 8           | 9.87 ms → 10.0 ms | 19.3 ms → 19.4 ms | 19.4 ms → 19.6 ms | 788.5 → 776.5   | 174.9 MiB → 168.4 MiB |
| Bun     | Native | 8           | 4.46 ms → 3.45 ms | 6.94 ms → 5.30 ms | 9.08 ms → 7.24 ms | 1758.1 → 2034.8 | 95.4 MiB → 94.0 MiB   |
| Bun     | WASM   | 8           | 9.76 ms → 10.1 ms | 16.7 ms → 16.7 ms | 17.5 ms → 17.5 ms | 880.4 → 877.3   | 137.4 MiB → 137.6 MiB |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 208 / 239 ms   | 345 / 361 ms    | 304 / 327 ms     | 245 / 266 ms   |
| 100-page text report                        | 247 / 259 ms   | 446 / 470 ms    | 301 / 315 ms     | 238 / 266 ms   |
| 500-page statement                          | 278 / 290 ms   | 459 / 482 ms    | 322 / 336 ms     | 271 / 276 ms   |
| 100-page text report by pdfmake             | 269 / 285 ms   | 461 / 483 ms    | 328 / 345 ms     | 291 / 301 ms   |
| 1-page invoice, 10 Mbit/s                   | 637 / 655 ms   | 375 / 401 ms    | 836 / 841 ms     | 710 / 715 ms   |
| 100-page text report, 10 Mbit/s             | 787 / 806 ms   | 504 / 523 ms    | 1038 / 1052 ms   | 909 / 921 ms   |
| 500-page statement, 10 Mbit/s               | 853 / 870 ms   | 1567 / 1585 ms  | 1172 / 1184 ms   | 1056 / 1068 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1205 / 1226 ms | 803 / 811 ms    | 1486 / 1492 ms   | 1370 / 1385 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 567 / 575 ms   | –               | 741 / 745 ms     | 644 / 648 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 800 / 808 ms   | –               | 1089 / 1107 ms   | 974 / 1004 ms  |
| 1-page invoice, 10 Mbit/s, second visit     | 236 / 267 ms   | 390 / 407 ms    | 311 / 335 ms     | 288 / 295 ms   |
| 500-page statement, 10 Mbit/s, second visit | 512 / 525 ms   | 1588 / 1599 ms  | 651 / 674 ms     | 604 / 624 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 7.2 / 7.4 ms   | 9.2 / 9.6 ms   |
| 100-page text report, 200%            | 15.8 / 16.0 ms | 13.9 / 14.1 ms |
| 500-page statement, 100%              | 6.7 / 6.9 ms   | 9.5 / 9.8 ms   |
| 500-page statement, 200%              | 15.1 / 15.4 ms | 13.2 / 13.3 ms |
| 100-page text report by pdfmake, 100% | 11.0 / 11.3 ms | 16.1 / 17.1 ms |
| 100-page text report by pdfmake, 200% | 20.0 / 20.7 ms | 19.8 / 21.4 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.3.2 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.2 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.3, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.2 values were themselves projected onto the published v1.3.1 run. [Published v1.3.2 results](https://github.com/RentnerKev/RentnerPDF/blob/d4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf/README.md#performance)

| Focus area                                          | Published v1.3.2         | Re-measured v1.3.2       | Factors        | Projected v1.3.3         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1863.3 docs/s, 126.2 MiB | 1652.0 docs/s, 135.8 MiB | ×1.128, ×0.929 | 1835.5 docs/s, 126.5 MiB |
| HTTP invoice server, timer drift p99                | 0.91 ms at 3895.1 PDFs/s | 2.74 ms at 2027.4 PDFs/s | ×0.331, ×1.921 | 0.67 ms at 4408.6 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB      | 183.9 ms, 313.5 MiB      | ×1.371, ×1.039 | 259.8 ms, 303.3 MiB      |
| 100-page text report                                | 30.3 ms, 180.0 MiB       | 25.1 ms, 176.3 MiB       | ×1.205, ×1.021 | 30.2 ms, 185.2 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.2 (UTC) | v1.3.3 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6973P-C (4 available cores)        | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S11            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-23   | 2026-12-23   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 51429000702 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
