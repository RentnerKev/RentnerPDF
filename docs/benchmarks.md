# RentnerPDF v1.3.2 vs v1.3.1 benchmarks

Each measurement reads **v1.3.1 → v1.3.2**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.3.1 (`db406a1`)](https://github.com/RentnerKev/RentnerPDF/commit/db406a1cbb358f449a284f9d01246641045a3c6b) · [v1.3.2 (`01dc3e1`)](https://github.com/RentnerKev/RentnerPDF/commit/01dc3e1c81d3a3e47e0ff3d7059dc7cd55bf4123) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/50891589682) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.3.1 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.33 ms → 0.32 ms | 0.76 ms → 0.60 ms | 13666.9 → 13267.3 | 162.1 ms → 165.9 ms | 121.9 MiB → 124.3 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.37 ms → 0.37 ms | 0.43 ms → 0.43 ms | 6947.7 → 8239.5   | 247.4 ms → 232.7 ms | 146.2 MiB → 139.6 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.17 ms → 0.17 ms | 0.21 ms → 0.21 ms | 15435.7 → 14627.5 | 42.8 ms → 39.6 ms   | 72.0 MiB → 72.2 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.23 ms → 0.22 ms | 0.30 ms → 0.29 ms | 9789.9 → 8174.2   | 76.8 ms → 79.5 ms   | 113.3 MiB → 117.5 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.09 ms → 1.11 ms | 1.37 ms → 1.34 ms | 1240.7 → 1218.6 | 161.7 ms → 166.4 ms | 140.7 MiB → 141.5 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.30 ms → 1.30 ms | 1.69 ms → 1.65 ms | 947.9 → 956.3   | 255.1 ms → 257.5 ms | 172.4 MiB → 174.5 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.78 ms → 0.78 ms | 0.86 ms → 0.88 ms | 1503.8 → 1505.6 | 41.8 ms → 42.8 ms   | 91.5 MiB → 93.8 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.96 ms → 0.95 ms | 1.37 ms → 1.32 ms | 1146.4 → 1175.9 | 95.6 ms → 95.4 ms   | 130.5 MiB → 134.0 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 25.8 ms → 26.1 ms | 26.4 ms → 27.0 ms | 39.2 → 38.8 | 199.4 ms → 203.8 ms | 181.3 MiB → 179.2 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 55.5 ms → 56.4 ms | 58.8 ms → 59.7 ms | 18.3 → 18.0 | 351.4 ms → 359.9 ms | 230.7 MiB → 226.2 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 25.3 ms → 25.5 ms | 26.9 ms → 26.7 ms | 39.5 → 39.3 | 73.9 ms → 77.3 ms   | 117.1 MiB → 118.8 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 57.3 ms → 57.6 ms | 61.7 ms → 62.3 ms | 17.6 → 17.5 | 206.9 ms → 203.7 ms | 176.8 MiB → 179.4 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 92.9 ms → 92.5 ms   | 97.1 ms → 94.9 ms   | 10.7 → 11.0 | 299.9 ms → 314.7 ms | 192.4 MiB → 196.1 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 133.7 ms → 134.9 ms | 139.6 ms → 143.0 ms | 7.56 → 7.65 | 519.8 ms → 526.5 ms | 209.9 MiB → 206.8 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 91.9 ms → 89.9 ms   | 100.8 ms → 93.3 ms  | 10.8 → 11.0 | 167.6 ms → 170.8 ms | 154.2 MiB → 153.8 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 120.8 ms → 120.0 ms | 124.8 ms → 121.8 ms | 8.34 → 8.41 | 467.2 ms → 386.4 ms | 162.4 MiB → 157.5 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s        | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.91 ms → 1.92 ms | 2.04 ms → 2.08 ms | 556.0 → 536.8 | 175.8 ms → 184.0 ms | 191.3 MiB → 192.4 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.20 ms → 2.21 ms | 2.86 ms → 2.94 ms | 470.7 → 476.4 | 282.7 ms → 288.0 ms | 241.3 MiB → 227.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.97 ms → 1.78 ms | 2.58 ms → 2.53 ms | 520.1 → 525.9 | 53.2 ms → 55.8 ms   | 109.0 MiB → 112.9 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 2.12 ms → 2.13 ms | 2.67 ms → 2.82 ms | 534.1 → 536.4 | 126.7 ms → 131.6 ms | 166.4 MiB → 163.9 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.74 ms → 0.76 ms | 1.07 ms → 0.81 ms | 1975.2 → 2267.7 | 204.9 ms → 190.1 ms | 122.7 MiB → 125.2 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.80 ms → 0.80 ms | 1.04 ms → 1.02 ms | 1716.1 → 1709.9 | 249.0 ms → 259.7 ms | 153.1 MiB → 148.6 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.46 ms → 0.46 ms | 0.51 ms → 0.50 ms | 2797.3 → 2648.5 | 46.1 ms → 48.0 ms   | 79.4 MiB → 79.7 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.60 ms → 0.60 ms | 0.84 ms → 0.82 ms | 1811.7 → 1901.2 | 100.7 ms → 104.2 ms | 122.0 MiB → 121.0 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.69 ms → 0.79 ms | 0.83 ms → 1.00 ms | 2015.3 → 1993.8 | 177.1 ms → 188.8 ms | 135.2 MiB → 135.4 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.84 ms → 0.85 ms | 1.12 ms → 1.14 ms | 1625.2 → 1611.4 | 260.6 ms → 271.5 ms | 166.7 MiB → 166.4 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.45 ms → 0.46 ms | 0.50 ms → 0.57 ms | 2533.6 → 2208.5 | 46.0 ms → 58.0 ms   | 85.6 MiB → 86.7 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.56 ms → 0.56 ms | 0.85 ms → 0.85 ms | 2027.1 → 2016.8 | 107.7 ms → 109.1 ms | 132.3 MiB → 133.1 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 594.6 → 623.3   | 1.99 ms → 1.90 ms | 116.1 MiB → 114.5 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 863.5 → 1024.1  | 2.27 ms → 2.10 ms | 119.3 MiB → 118.0 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1087.6 → 1337.3 | 2.41 ms → 2.35 ms | 120.2 MiB → 120.2 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1358.1 → 1458.2 | 2.48 ms → 2.46 ms | 119.9 MiB → 120.1 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1221.2 → 1544.1 | 2.52 ms → 2.49 ms | 132.6 MiB → 129.0 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1454.7 → 1448.6 | 2.18 ms → 2.20 ms | 127.1 MiB → 129.5 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 425.5 → 430.0   | 3.47 ms → 3.48 ms | 188.0 MiB → 192.0 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 701.6 → 719.0   | 4.03 ms → 3.86 ms | 232.4 MiB → 240.4 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 788.3 → 758.0   | 5.04 ms → 5.24 ms | 320.8 MiB → 338.4 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 747.4 → 700.4   | 5.33 ms → 5.69 ms | 525.5 MiB → 502.4 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 692.1 → 537.7   | 5.76 ms → 7.40 ms | 769.0 MiB → 812.2 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1068.6 → 1123.7 | 3.56 ms → 3.53 ms | 355.7 MiB → 358.0 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 633.6 → 640.3   | 1.97 ms → 1.94 ms | 89.7 MiB → 87.3 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1044.6 → 1047.6 | 2.16 ms → 2.16 ms | 90.8 MiB → 91.4 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1400.2 → 1325.3 | 2.39 ms → 2.47 ms | 90.9 MiB → 92.2 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1474.6 → 1504.2 | 2.56 ms → 2.49 ms | 96.8 MiB → 93.5 MiB   |
| Bun     | Native | 1,000    | 16               | Async   | 1531.2 → 1520.4 | 2.50 ms → 2.57 ms | 97.0 MiB → 101.8 MiB  |
| Bun     | Native | 10,000   | 4                | Async   | 1551.5 → 1542.2 | 2.12 ms → 2.12 ms | 106.5 MiB → 108.8 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 448.1 → 439.0   | 3.75 ms → 3.82 ms | 141.0 MiB → 146.0 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 576.9 → 496.5   | 5.96 ms → 6.63 ms | 201.7 MiB → 204.3 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 495.7 → 458.7   | 7.90 ms → 8.27 ms | 294.9 MiB → 292.7 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 412.0 → 391.2   | 9.61 ms → 10.1 ms | 472.0 MiB → 480.7 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 274.1 → 270.4   | 14.5 ms → 14.5 ms | 743.3 MiB → 746.9 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 929.2 → 903.0   | 4.26 ms → 4.39 ms | 338.3 MiB → 340.1 MiB |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s         | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice                | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | -------------- | --------------- | ----------------- | ------------------------------------ | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 446.1 → 229.1  | 0.75× → 0.37×   | 2.71 ms → 4.88 ms | +0.73 ms (+37 %) → +2.97 ms (+157 %) | 233.3 MiB → 237.7 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 931.5 → 328.6  | 0.86× → 0.25×   | 3.16 ms → 5.55 ms | +0.75 ms (+31 %) → +3.20 ms (+136 %) | 246.1 MiB → 254.6 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 338.0 → 194.5  | 0.79× → 0.45×   | 4.29 ms → 6.50 ms | +0.82 ms (+24 %) → +3.02 ms (+87 %)  | 301.1 MiB → 297.6 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 625.8 → 382.9  | 0.79× → 0.51×   | 6.36 ms → 10.4 ms | +1.32 ms (+26 %) → +5.12 ms (+98 %)  | 426.9 MiB → 440.4 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 495.2 → 237.6  | 0.78× → 0.37×   | 2.59 ms → 4.80 ms | +0.62 ms (+31 %) → +2.86 ms (+147 %) | 97.2 MiB → 98.8 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1010.9 → 339.3 | 0.72× → 0.26×   | 3.11 ms → 5.52 ms | +0.73 ms (+30 %) → +3.05 ms (+124 %) | 105.3 MiB → 109.1 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 356.8 → 204.3  | 0.80× → 0.47×   | 4.50 ms → 6.60 ms | +0.75 ms (+20 %) → +2.77 ms (+72 %)  | 149.2 MiB → 148.1 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 405.8 → 267.1  | 0.82× → 0.58×   | 9.79 ms → 14.8 ms | +1.89 ms (+24 %) → +6.57 ms (+79 %)  | 310.0 MiB → 340.2 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1022.8 → 1010.9 | 0.94 ms → 0.94 ms | 1.46 ms → 1.49 ms   | 111.6 MiB → 113.0 MiB |
| Node.js | Native | 4           | 400      | 1967.2 → 2015.1 | 1.86 ms → 1.81 ms | 4.89 ms → 3.67 ms   | 115.6 MiB → 116.7 MiB |
| Node.js | Native | 16          | 400      | 2240.0 → 2199.0 | 6.58 ms → 6.94 ms | 13.0 ms → 13.0 ms   | 116.6 MiB → 116.6 MiB |
| Node.js | Native | 64          | 640      | 2360.2 → 2320.9 | 23.4 ms → 24.3 ms | 48.1 ms → 50.5 ms   | 133.9 MiB → 135.9 MiB |
| Node.js | WASM   | 1           | 400      | 633.3 → 629.1   | 1.24 ms → 1.23 ms | 4.36 ms → 4.36 ms   | 157.2 MiB → 152.1 MiB |
| Node.js | WASM   | 4           | 400      | 632.2 → 634.5   | 5.12 ms → 5.10 ms | 17.0 ms → 17.2 ms   | 158.0 MiB → 156.6 MiB |
| Node.js | WASM   | 16          | 400      | 613.3 → 623.8   | 22.6 ms → 21.6 ms | 96.9 ms → 73.5 ms   | 166.6 MiB → 161.6 MiB |
| Node.js | WASM   | 64          | 640      | 686.9 → 675.1   | 81.0 ms → 82.5 ms | 171.1 ms → 178.6 ms | 196.9 MiB → 178.4 MiB |
| Bun     | Native | 1           | 400      | 975.6 → 969.0   | 0.91 ms → 0.88 ms | 2.34 ms → 2.63 ms   | 84.8 MiB → 87.2 MiB   |
| Bun     | Native | 4           | 400      | 1810.3 → 1777.0 | 1.97 ms → 1.96 ms | 5.33 ms → 5.20 ms   | 91.6 MiB → 88.6 MiB   |
| Bun     | Native | 16          | 400      | 1978.0 → 2021.9 | 7.30 ms → 7.61 ms | 14.8 ms → 15.3 ms   | 93.1 MiB → 96.0 MiB   |
| Bun     | Native | 64          | 640      | 2211.6 → 2269.5 | 28.0 ms → 27.5 ms | 53.4 ms → 45.4 ms   | 101.3 MiB → 102.7 MiB |
| Bun     | WASM   | 1           | 400      | 652.3 → 686.4   | 1.19 ms → 1.14 ms | 4.99 ms → 3.63 ms   | 136.7 MiB → 133.9 MiB |
| Bun     | WASM   | 4           | 400      | 646.3 → 669.5   | 5.06 ms → 5.01 ms | 14.9 ms → 13.8 ms   | 133.1 MiB → 136.1 MiB |
| Bun     | WASM   | 16          | 400      | 674.5 → 635.3   | 20.0 ms → 22.0 ms | 47.1 ms → 53.7 ms   | 139.0 MiB → 136.6 MiB |
| Bun     | WASM   | 64          | 640      | 726.9 → 713.9   | 75.1 ms → 81.7 ms | 157.4 ms → 170.0 ms | 146.0 MiB → 146.4 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1663.8 ms → 1639.3 ms | 1709.9 ms → 1661.2 ms | 0.60 → 0.61 | – → –       | 1.46 GiB → 1.43 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 3213.6 ms → 3230.9 ms | 3214.7 ms → 3240.9 ms | 0.31 → 0.31 | – → –       | 1.72 GiB → 1.75 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1644.4 ms → 1616.6 ms | 1768.1 ms → 1623.9 ms | 0.61 → 0.62 | – → –       | 1.44 GiB → 1.30 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 3243.7 ms → 3229.9 ms | 3247.2 ms → 3231.8 ms | 0.31 → 0.31 | – → –       | 1.54 GiB → 1.54 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 182.8 ms → 181.0 ms | 190.7 ms → 184.5 ms | 5.52 → 5.53 | 397.0 ms → 393.6 ms | 299.5 MiB → 314.6 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 268.1 ms → 252.3 ms | 281.8 ms → 267.1 ms | 3.71 → 3.92 | 761.8 ms → 761.5 ms | 277.4 MiB → 287.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 181.5 ms → 185.4 ms | 208.1 ms → 188.6 ms | 5.00 → 5.30 | 330.4 ms → 294.1 ms | 264.9 MiB → 257.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 248.3 ms → 239.3 ms | 260.6 ms → 251.3 ms | 4.04 → 4.17 | 560.1 ms → 521.4 ms | 230.4 MiB → 234.5 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.74 ms → 1.47 ms | 3.39 ms → 2.61 ms | 5.71 ms → 5.40 ms | 3043.9 → 3174.3 | 159.0 MiB → 162.2 MiB |
| Node.js | WASM   | 8           | 7.54 ms → 7.64 ms | 13.9 ms → 13.7 ms | 15.0 ms → 15.0 ms | 1014.2 → 1013.5 | 178.0 MiB → 168.7 MiB |
| Bun     | Native | 8           | 3.22 ms → 2.66 ms | 5.59 ms → 4.33 ms | 6.91 ms → 5.55 ms | 2356.5 → 2703.2 | 95.2 MiB → 96.4 MiB   |
| Bun     | WASM   | 8           | 6.94 ms → 6.54 ms | 12.6 ms → 11.9 ms | 13.4 ms → 13.3 ms | 1146.1 → 1152.9 | 135.7 MiB → 137.1 MiB |

## README projection

The README table keeps the published v1.3.1 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.3.1 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.3.2, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.3.1 values were themselves projected onto the published v1.3.0 run after the release, so the README of the v1.3.1 tag shows them unprojected. [Published v1.3.1 results](https://github.com/RentnerKev/RentnerPDF/blob/4db0647632de99221cba8f577559dd4ba6962c88/README.md#performance)

| Focus area                                          | Published v1.3.1         | Re-measured v1.3.1       | Factors        | Projected v1.3.2         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1871.1 docs/s, 123.9 MiB | 1454.7 docs/s, 127.1 MiB | ×1.286, ×0.975 | 1863.3 docs/s, 126.2 MiB |
| HTTP invoice server, timer drift p99                | 1.08 ms at 3735.0 PDFs/s | 1.74 ms at 3043.9 PDFs/s | ×0.620, ×1.227 | 0.91 ms at 3895.1 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 254.5 ms, 310.0 MiB      | 182.8 ms, 299.5 MiB      | ×1.393, ×1.035 | 252.1 ms, 325.7 MiB      |
| 100-page text report                                | 29.8 ms, 182.0 MiB       | 25.8 ms, 181.3 MiB       | ×1.157, ×1.004 | 30.3 ms, 180.0 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.3.1 (UTC) | v1.3.2 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S4             | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | AMD EPYC 7763 64-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S11            | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S12            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |
| S13            | ubuntu26 20261214.36.1 | x64          | AMD EPYC 9V74 80-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2026-12-21   | 2026-12-21   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 50891589682 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
