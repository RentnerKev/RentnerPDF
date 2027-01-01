# RentnerPDF v1.5.0 vs v1.4.0 benchmarks

Each measurement reads **v1.4.0 → v1.5.0**. Both versions ran the same workload on the same machine within each group. All required PDF correctness checks passed for the 48 paired measurements. [v1.4.0 (`e7deaa9`)](https://github.com/RentnerKev/RentnerPDF/commit/e7deaa9306151b9b84fb83e3082c8456de756ca5) · [v1.5.0 (`89502cc`)](https://github.com/RentnerKev/RentnerPDF/commit/89502cc3960f972f72fc66dec53b44c29b04dccc) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/53141059459) · [Raw results](benchmark-results.json)

The [README performance table](../README.md#performance) includes pdfmake 0.3.16 and React-PDF 4.9.2 for the four focus areas. Each reference used the same runner and Node.js version as the RentnerPDF releases for its scenario. The [raw results](benchmark-results.json) include their measurements and unsupported workloads. The README projects its figures onto the published v1.4.0 run, as the [README projection](#readme-projection) describes.

Warm timings measure repeated renders in one process. When a scenario has no throughput batch, its rate is calculated from the warm median. Cold timings include starting a fresh process, loading the engine and rendering once. Peak RSS is the highest resident memory reported by the process. Timings on shared runners can vary between runs.

## S1 – Hello world, one page

| Runtime | Engine | Warm median       | Warm p95          | Docs/s            | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | ----------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.49 ms → 0.49 ms | 0.60 ms → 0.63 ms | 13899.2 → 14002.0 | 171.1 ms → 184.0 ms | 125.4 MiB → 130.2 MiB | 6.5 KiB → 6.5 KiB |
| Node.js | WASM   | 0.48 ms → 0.60 ms | 0.67 ms → 0.71 ms | 9840.8 → 9193.8   | 221.4 ms → 249.9 ms | 143.3 MiB → 155.8 MiB | 6.5 KiB → 6.5 KiB |
| Bun     | Native | 0.13 ms → 0.13 ms | 0.19 ms → 0.17 ms | 15220.3 → 16377.9 | 47.1 ms → 49.6 ms   | 73.3 MiB → 75.1 MiB   | 6.5 KiB → 6.5 KiB |
| Bun     | WASM   | 0.18 ms → 0.17 ms | 0.33 ms → 0.29 ms | 12064.1 → 12590.2 | 88.9 ms → 95.1 ms   | 114.4 MiB → 116.2 MiB | 6.5 KiB → 6.5 KiB |

## S2 – One-page invoice (logo, address block, 20-row table, footer with "Page x of y")

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 1.10 ms → 1.37 ms | 1.35 ms → 1.69 ms | 1515.4 → 1448.7 | 172.5 ms → 187.3 ms | 143.2 MiB → 144.5 MiB | 24.3 KiB → 24.3 KiB |
| Node.js | WASM   | 1.39 ms → 1.79 ms | 1.94 ms → 2.27 ms | 1198.8 → 1122.7 | 260.7 ms → 283.4 ms | 178.2 MiB → 189.2 MiB | 24.3 KiB → 24.3 KiB |
| Bun     | Native | 0.67 ms → 0.73 ms | 0.96 ms → 1.08 ms | 2048.1 → 2076.1 | 48.2 ms → 55.7 ms   | 93.5 MiB → 94.2 MiB   | 24.3 KiB → 24.3 KiB |
| Bun     | WASM   | 0.85 ms → 1.00 ms | 1.33 ms → 1.54 ms | 1599.2 → 1291.6 | 103.1 ms → 111.9 ms | 139.7 MiB → 142.7 MiB | 24.3 KiB → 24.3 KiB |

## S3 – 100-page text report (headings, paragraphs)

| Runtime | Engine | Warm median       | Warm p95          | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 25.0 ms → 25.9 ms | 26.8 ms → 27.4 ms | 42.9 → 39.1 | 201.0 ms → 215.2 ms | 178.8 MiB → 182.8 MiB | 282.6 KiB → 282.6 KiB |
| Node.js | WASM   | 46.5 ms → 46.7 ms | 48.0 ms → 56.9 ms | 21.2 → 21.5 | 344.2 ms → 364.7 ms | 226.2 MiB → 220.6 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | Native | 23.2 ms → 25.6 ms | 26.3 ms → 27.2 ms | 42.2 → 38.6 | 79.8 ms → 83.9 ms   | 120.3 MiB → 120.3 MiB | 282.6 KiB → 282.6 KiB |
| Bun     | WASM   | 50.6 ms → 49.3 ms | 53.2 ms → 55.9 ms | 20.6 → 20.2 | 199.0 ms → 207.2 ms | 182.4 MiB → 182.2 MiB | 282.6 KiB → 282.6 KiB |

## S4 – Multi-page table (10,000 rows, repeated header, zebra rows)

| Runtime | Engine | Warm median        | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ------------------ | ------------------- | ----------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 65.6 ms → 62.9 ms  | 67.9 ms → 64.3 ms   | 15.9 → 16.2 | 279.7 ms → 283.5 ms | 201.3 MiB → 203.7 MiB | 648.6 KiB → 648.6 KiB |
| Node.js | WASM   | 99.1 ms → 100.1 ms | 102.2 ms → 102.9 ms | 10.3 → 10.1 | 463.5 ms → 497.9 ms | 210.6 MiB → 220.6 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | Native | 62.1 ms → 60.6 ms  | 64.8 ms → 61.6 ms   | 16.7 → 16.7 | 142.9 ms → 147.1 ms | 157.1 MiB → 150.0 MiB | 648.6 KiB → 648.6 KiB |
| Bun     | WASM   | 94.4 ms → 94.4 ms  | 98.3 ms → 96.4 ms   | 10.6 → 10.6 | 347.2 ms → 351.7 ms | 171.6 MiB → 175.5 MiB | 648.6 KiB → 648.6 KiB |

## S5 – Image-heavy: 50 JPEGs + 20 PNGs with alpha

| Runtime | Engine | Warm median       | Warm p95          | Docs/s         | Cold median         | Peak RSS              | PDF size              |
| ------- | ------ | ----------------- | ----------------- | -------------- | ------------------- | --------------------- | --------------------- |
| Node.js | Native | 1.54 ms → 1.68 ms | 2.02 ms → 2.06 ms | 850.6 → 823.0  | 182.1 ms → 190.1 ms | 189.9 MiB → 180.7 MiB | 965.7 KiB → 965.7 KiB |
| Node.js | WASM   | 2.20 ms → 2.34 ms | 3.01 ms → 3.19 ms | 641.6 → 577.0  | 277.8 ms → 318.2 ms | 226.1 MiB → 200.6 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | Native | 1.47 ms → 1.63 ms | 1.75 ms → 1.86 ms | 1018.8 → 901.7 | 58.0 ms → 64.3 ms   | 117.4 MiB → 115.5 MiB | 965.7 KiB → 965.7 KiB |
| Bun     | WASM   | 1.78 ms → 1.66 ms | 2.60 ms → 2.63 ms | 735.0 → 786.7  | 131.6 ms → 137.3 ms | 163.6 MiB → 170.1 MiB | 965.7 KiB → 965.7 KiB |

## S6 – Multilingual typography

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size            |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ------------------- |
| Node.js | Native | 0.90 ms → 0.94 ms | 0.96 ms → 1.00 ms | 2361.9 → 2223.4 | 174.7 ms → 183.8 ms | 125.9 MiB → 130.5 MiB | 24.8 KiB → 24.8 KiB |
| Node.js | WASM   | 0.92 ms → 0.92 ms | 1.17 ms → 1.13 ms | 1522.7 → 1518.6 | 244.6 ms → 266.4 ms | 153.3 MiB → 161.4 MiB | 24.8 KiB → 24.8 KiB |
| Bun     | Native | 0.51 ms → 0.52 ms | 0.56 ms → 0.57 ms | 2605.8 → 2637.5 | 42.1 ms → 46.3 ms   | 80.3 MiB → 80.8 MiB   | 24.8 KiB → 24.8 KiB |
| Bun     | WASM   | 0.69 ms → 0.69 ms | 0.92 ms → 0.93 ms | 1726.3 → 1687.9 | 94.5 ms → 99.9 ms   | 126.0 MiB → 129.0 MiB | 24.8 KiB → 24.8 KiB |

## S7 – Twenty SVG line charts

| Runtime | Engine | Warm median       | Warm p95          | Docs/s          | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ----------------- | ----------------- | --------------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 0.82 ms → 0.85 ms | 0.92 ms → 1.00 ms | 2064.2 → 2240.9 | 172.5 ms → 184.7 ms | 137.2 MiB → 142.0 MiB | 9.6 KiB → 9.6 KiB |
| Node.js | WASM   | 0.90 ms → 0.95 ms | 1.16 ms → 1.18 ms | 1558.9 → 1578.1 | 264.1 ms → 281.6 ms | 171.1 MiB → 178.0 MiB | 9.6 KiB → 9.6 KiB |
| Bun     | Native | 0.48 ms → 0.50 ms | 0.56 ms → 0.57 ms | 3065.5 → 2860.8 | 42.3 ms → 48.6 ms   | 91.5 MiB → 91.9 MiB   | 9.6 KiB → 9.6 KiB |
| Bun     | WASM   | 0.63 ms → 0.63 ms | 0.90 ms → 0.90 ms | 2146.6 → 2112.0 | 100.0 ms → 106.6 ms | 138.2 MiB → 146.4 MiB | 9.6 KiB → 9.6 KiB |

## S8 – Mass generation: batches of 1,000 and 10,000 distinct S2 invoices

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s          | CPU per invoice   | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | --------------- | ----------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 615.1 → 648.1   | 1.91 ms → 1.83 ms | 117.7 MiB → 119.8 MiB |
| Node.js | Native | 1,000    | 2                | Async   | 1072.2 → 1038.8 | 1.97 ms → 2.05 ms | 119.0 MiB → 120.4 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 1383.1 → 1402.4 | 2.29 ms → 2.24 ms | 119.7 MiB → 122.8 MiB |
| Node.js | Native | 1,000    | 8                | Async   | 1589.4 → 1589.0 | 2.36 ms → 2.32 ms | 121.6 MiB → 131.0 MiB |
| Node.js | Native | 1,000    | 16               | Async   | 1628.5 → 1645.4 | 2.38 ms → 2.36 ms | 128.8 MiB → 132.7 MiB |
| Node.js | Native | 10,000   | 4                | Async   | 1507.8 → 1485.1 | 2.10 ms → 2.13 ms | 136.4 MiB → 141.8 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 447.3 → 434.6   | 3.43 ms → 3.55 ms | 182.7 MiB → 190.0 MiB |
| Node.js | WASM   | 1,000    | 2                | Workers | 748.6 → 730.5   | 3.74 ms → 3.90 ms | 232.0 MiB → 245.4 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 798.6 → 850.5   | 4.99 ms → 4.69 ms | 317.8 MiB → 330.4 MiB |
| Node.js | WASM   | 1,000    | 8                | Workers | 830.1 → 751.7   | 4.80 ms → 5.29 ms | 509.4 MiB → 572.1 MiB |
| Node.js | WASM   | 1,000    | 16               | Workers | 694.4 → 759.1   | 5.71 ms → 5.20 ms | 819.4 MiB → 870.5 MiB |
| Node.js | WASM   | 10,000   | 4                | Workers | 1184.6 → 1211.8 | 3.36 ms → 3.28 ms | 344.2 MiB → 366.7 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 644.7 → 627.5   | 1.91 ms → 1.99 ms | 87.8 MiB → 90.3 MiB   |
| Bun     | Native | 1,000    | 2                | Async   | 1058.8 → 1062.4 | 2.07 ms → 2.08 ms | 90.8 MiB → 92.1 MiB   |
| Bun     | Native | 1,000    | 4                | Async   | 1425.0 → 1358.2 | 2.30 ms → 2.45 ms | 93.3 MiB → 94.7 MiB   |
| Bun     | Native | 1,000    | 8                | Async   | 1588.0 → 1510.3 | 2.38 ms → 2.49 ms | 95.3 MiB → 101.1 MiB  |
| Bun     | Native | 1,000    | 16               | Async   | 1524.2 → 1553.9 | 2.52 ms → 2.50 ms | 100.5 MiB → 100.4 MiB |
| Bun     | Native | 10,000   | 4                | Async   | 1588.8 → 1552.0 | 2.04 ms → 2.09 ms | 108.0 MiB → 110.3 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 462.4 → 463.8   | 3.60 ms → 3.66 ms | 147.6 MiB → 150.7 MiB |
| Bun     | WASM   | 1,000    | 2                | Workers | 612.1 → 608.6   | 5.59 ms → 5.67 ms | 210.2 MiB → 224.8 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 549.2 → 590.3   | 6.98 ms → 6.70 ms | 320.4 MiB → 322.7 MiB |
| Bun     | WASM   | 1,000    | 8                | Workers | 523.4 → 500.6   | 7.57 ms → 7.91 ms | 493.6 MiB → 522.7 MiB |
| Bun     | WASM   | 1,000    | 16               | Workers | 340.9 → 306.3   | 11.6 ms → 12.8 ms | 778.3 MiB → 809.2 MiB |
| Bun     | WASM   | 10,000   | 4                | Workers | 1028.4 → 1052.2 | 3.86 ms → 3.78 ms | 355.3 MiB → 357.7 MiB |

### S8 rounds

Both releases ran the batch of 10,000 invoices on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the batch of 10,000 invoices. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median                | Change | Spread         |
| ------- | ---------------- | --------------------- | ------ | -------------- |
| Node.js | Docs/s           | 1507.8 → 1485.1       | -1.9%  | -2.8% to -0.2% |
| Node.js | CPU per invoice  | 2.10 ms → 2.13 ms     | +1.6%  | +0.1% to +2.8% |
| Node.js | CPU cores in use | 3.17 → 3.16           | -0.2%  | -0.9% to +0.8% |
| Node.js | Peak RSS         | 136.4 MiB → 141.8 MiB | +4.0%  | +0.9% to +9.4% |
| Bun     | Docs/s           | 1588.8 → 1552.0       | -2.2%  | -3.1% to -1.0% |
| Bun     | CPU per invoice  | 2.04 ms → 2.09 ms     | +1.5%  | +1.3% to +2.5% |
| Bun     | CPU cores in use | 3.25 → 3.23           | -0.5%  | -1.0% to +0.4% |
| Bun     | Peak RSS         | 108.0 MiB → 110.3 MiB | +2.4%  | +0.9% to +3.3% |

### S8 e-invoices

Each invoice in these batches embeds its Factur-X XML (profile EN 16931) through `eInvoice` on `Document`, in a PDF/A-3b file, checked by the validation that the release applies to every invoice it writes. Docs/s vs plain and extra CPU per invoice compare each batch with the plain batch of the same size and parallel renders in the same run; their change between the releases is the change in what writing, checking and embedding the XML costs.

| Runtime | Engine | Invoices | Parallel renders | Mode    | Docs/s        | Docs/s vs plain | CPU per invoice   | Extra CPU per invoice               | Peak RSS              |
| ------- | ------ | -------- | ---------------- | ------- | ------------- | --------------- | ----------------- | ----------------------------------- | --------------------- |
| Node.js | Native | 1,000    | 1                | Async   | 358.4 → 363.7 | 0.58× → 0.56×   | 3.26 ms → 3.27 ms | +1.34 ms (+70 %) → +1.44 ms (+79 %) | 219.2 MiB → 250.5 MiB |
| Node.js | Native | 1,000    | 4                | Async   | 801.8 → 757.5 | 0.58× → 0.54×   | 3.78 ms → 3.92 ms | +1.49 ms (+65 %) → +1.68 ms (+75 %) | 231.8 MiB → 252.9 MiB |
| Node.js | WASM   | 1,000    | 1                | Workers | 288.0 → 282.8 | 0.64× → 0.65×   | 4.85 ms → 5.05 ms | +1.42 ms (+41 %) → +1.50 ms (+42 %) | 302.9 MiB → 341.9 MiB |
| Node.js | WASM   | 1,000    | 4                | Workers | 579.1 → 579.1 | 0.73× → 0.68×   | 6.87 ms → 6.87 ms | +1.89 ms (+38 %) → +2.18 ms (+46 %) | 433.9 MiB → 457.8 MiB |
| Bun     | Native | 1,000    | 1                | Async   | 381.7 → 383.9 | 0.59× → 0.61×   | 3.18 ms → 3.24 ms | +1.27 ms (+66 %) → +1.25 ms (+63 %) | 98.6 MiB → 103.6 MiB  |
| Bun     | Native | 1,000    | 4                | Async   | 806.0 → 787.8 | 0.57× → 0.58×   | 3.89 ms → 3.94 ms | +1.59 ms (+69 %) → +1.49 ms (+61 %) | 113.1 MiB → 120.7 MiB |
| Bun     | WASM   | 1,000    | 1                | Workers | 303.7 → 309.0 | 0.66× → 0.67×   | 4.98 ms → 5.01 ms | +1.38 ms (+38 %) → +1.36 ms (+37 %) | 152.5 MiB → 157.9 MiB |
| Bun     | WASM   | 1,000    | 4                | Workers | 408.9 → 406.6 | 0.74× → 0.69×   | 9.68 ms → 9.72 ms | +2.69 ms (+39 %) → +3.02 ms (+45 %) | 341.8 MiB → 360.1 MiB |

## S9 – Concurrency: N parallel render() calls of the S2 invoice in one process

| Runtime | Engine | Concurrency | Invoices | Docs/s          | Latency p50       | Latency p99         | Peak RSS              |
| ------- | ------ | ----------- | -------- | --------------- | ----------------- | ------------------- | --------------------- |
| Node.js | Native | 1           | 400      | 1143.0 → 1020.2 | 0.84 ms → 0.98 ms | 1.31 ms → 1.43 ms   | 113.1 MiB → 116.3 MiB |
| Node.js | Native | 4           | 400      | 2210.2 → 2116.8 | 1.69 ms → 1.72 ms | 3.59 ms → 3.57 ms   | 117.3 MiB → 119.7 MiB |
| Node.js | Native | 16          | 400      | 2547.9 → 2455.1 | 6.29 ms → 6.28 ms | 10.9 ms → 10.9 ms   | 116.6 MiB → 126.4 MiB |
| Node.js | Native | 64          | 640      | 2602.9 → 2579.5 | 23.2 ms → 23.6 ms | 42.9 ms → 45.3 ms   | 135.5 MiB → 140.2 MiB |
| Node.js | WASM   | 1           | 400      | 672.2 → 586.3   | 1.23 ms → 1.31 ms | 3.77 ms → 3.85 ms   | 162.3 MiB → 163.6 MiB |
| Node.js | WASM   | 4           | 400      | 634.8 → 616.9   | 4.93 ms → 5.09 ms | 28.2 ms → 29.2 ms   | 155.5 MiB → 163.7 MiB |
| Node.js | WASM   | 16          | 400      | 657.0 → 617.4   | 19.2 ms → 20.2 ms | 55.2 ms → 96.7 ms   | 153.3 MiB → 168.6 MiB |
| Node.js | WASM   | 64          | 640      | 697.4 → 661.1   | 77.4 ms → 82.1 ms | 190.4 ms → 201.0 ms | 170.7 MiB → 189.6 MiB |
| Bun     | Native | 1           | 400      | 986.8 → 990.9   | 0.91 ms → 0.92 ms | 2.66 ms → 2.72 ms   | 87.7 MiB → 87.2 MiB   |
| Bun     | Native | 4           | 400      | 1897.4 → 1926.9 | 1.84 ms → 1.86 ms | 4.93 ms → 4.39 ms   | 90.3 MiB → 92.5 MiB   |
| Bun     | Native | 16          | 400      | 2264.9 → 2235.1 | 6.69 ms → 6.78 ms | 13.5 ms → 14.6 ms   | 96.8 MiB → 96.0 MiB   |
| Bun     | Native | 64          | 640      | 2546.7 → 2462.8 | 23.1 ms → 23.3 ms | 41.3 ms → 46.8 ms   | 105.7 MiB → 104.9 MiB |
| Bun     | WASM   | 1           | 400      | 680.8 → 692.5   | 1.18 ms → 1.17 ms | 4.73 ms → 3.63 ms   | 137.8 MiB → 142.7 MiB |
| Bun     | WASM   | 4           | 400      | 697.7 → 678.2   | 5.01 ms → 4.91 ms | 13.2 ms → 12.7 ms   | 139.4 MiB → 145.1 MiB |
| Bun     | WASM   | 16          | 400      | 698.8 → 660.8   | 21.0 ms → 21.8 ms | 40.7 ms → 41.4 ms   | 140.3 MiB → 143.3 MiB |
| Bun     | WASM   | 64          | 640      | 802.7 → 729.1   | 75.5 ms → 79.8 ms | 141.8 ms → 147.6 ms | 146.5 MiB → 147.2 MiB |

## S11 – Very large document: 5,000-page text report (S3 at 50 times the length)

| Runtime | Engine | Warm median           | Warm p95              | Docs/s      | Cold median | Peak RSS            | PDF size            |
| ------- | ------ | --------------------- | --------------------- | ----------- | ----------- | ------------------- | ------------------- |
| Node.js | Native | 1567.0 ms → 1592.6 ms | 1569.2 ms → 1617.7 ms | 0.64 → 0.63 | – → –       | 1.46 GiB → 1.44 GiB | 13.0 MiB → 13.0 MiB |
| Node.js | WASM   | 2959.1 ms → 2971.4 ms | 2963.1 ms → 2976.6 ms | 0.34 → 0.34 | – → –       | 1.71 GiB → 1.73 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | Native | 1537.9 ms → 1555.3 ms | 1553.5 ms → 1563.6 ms | 0.65 → 0.64 | – → –       | 1.32 GiB → 1.33 GiB | 13.0 MiB → 13.0 MiB |
| Bun     | WASM   | 2959.2 ms → 2991.6 ms | 2980.8 ms → 2999.7 ms | 0.34 → 0.33 | – → –       | 1.43 GiB → 1.45 GiB | 13.0 MiB → 13.0 MiB |

## S12 – 500-page statement (24,000 rows, running totals)

| Runtime | Engine | Warm median         | Warm p95            | Docs/s      | Cold median         | Peak RSS              | PDF size          |
| ------- | ------ | ------------------- | ------------------- | ----------- | ------------------- | --------------------- | ----------------- |
| Node.js | Native | 199.7 ms → 204.3 ms | 204.2 ms → 208.8 ms | 5.01 → 4.91 | 440.4 ms → 468.2 ms | 304.5 MiB → 299.9 MiB | 1.6 MiB → 1.6 MiB |
| Node.js | WASM   | 278.2 ms → 285.4 ms | 283.1 ms → 311.7 ms | 3.63 → 3.48 | 814.1 ms → 876.4 ms | 276.9 MiB → 294.4 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | Native | 192.4 ms → 198.9 ms | 194.8 ms → 203.5 ms | 5.18 → 4.98 | 321.4 ms → 324.4 ms | 250.5 MiB → 249.1 MiB | 1.6 MiB → 1.6 MiB |
| Bun     | WASM   | 262.7 ms → 269.9 ms | 266.8 ms → 276.4 ms | 3.81 → 3.71 | 567.8 ms → 607.0 ms | 231.1 MiB → 237.0 MiB | 1.6 MiB → 1.6 MiB |

## S13 – Event-loop blocking under load: an HTTP server renders S2 invoices while a probe calls /health

| Runtime | Engine | Concurrency | Timer drift p99   | Health p99        | Invoice p99       | PDFs/s          | Peak RSS              |
| ------- | ------ | ----------- | ----------------- | ----------------- | ----------------- | --------------- | --------------------- |
| Node.js | Native | 8           | 1.49 ms → 1.49 ms | 2.75 ms → 2.80 ms | 5.13 ms → 5.25 ms | 3412.5 → 3341.6 | 162.3 MiB → 164.8 MiB |
| Node.js | WASM   | 8           | 7.42 ms → 7.85 ms | 14.4 ms → 15.1 ms | 15.1 ms → 15.6 ms | 1007.4 → 972.7  | 176.3 MiB → 183.5 MiB |
| Bun     | Native | 8           | 2.02 ms → 2.02 ms | 3.30 ms → 3.31 ms | 5.05 ms → 5.14 ms | 3178.4 → 3129.8 | 96.5 MiB → 98.8 MiB   |
| Bun     | WASM   | 8           | 6.78 ms → 6.79 ms | 12.3 ms → 12.3 ms | 13.6 ms → 13.7 ms | 1134.1 → 1126.3 | 141.6 MiB → 143.0 MiB |

### S13 rounds

Both releases ran the HTTP server on the native engine 8 times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the HTTP server. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.

| Runtime | Figure           | Median            | Change | Spread         |
| ------- | ---------------- | ----------------- | ------ | -------------- |
| Node.js | Timer drift p99  | 1.49 ms → 1.49 ms | +0.6%  | -3.2% to +8.4% |
| Node.js | PDFs/s           | 3412.5 → 3341.6   | -2.0%  | -3.3% to -0.6% |
| Node.js | CPU per PDF      | 0.99 ms → 1.02 ms | +2.6%  | +2.1% to +3.1% |
| Node.js | CPU cores in use | 3.37 → 3.39       | +0.7%  | -0.5% to +2.0% |
| Bun     | Timer drift p99  | 2.02 ms → 2.02 ms | -1.0%  | -4.8% to +5.0% |
| Bun     | PDFs/s           | 3178.4 → 3129.8   | -1.5%  | -2.4% to -0.9% |
| Bun     | CPU per PDF      | 0.99 ms → 1.01 ms | +1.9%  | +1.2% to +2.7% |
| Bun     | CPU cores in use | 3.15 → 3.17       | +0.3%  | -0.1% to +0.6% |

## PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 150 / 169 ms   | 254 / 267 ms    | 225 / 230 ms     | 183 / 190 ms   |
| 100-page text report                        | 178 / 190 ms   | 348 / 371 ms    | 217 / 236 ms     | 183 / 195 ms   |
| 500-page statement                          | 196 / 202 ms   | 370 / 383 ms    | 241 / 254 ms     | 204 / 211 ms   |
| 100-page text report by pdfmake             | 184 / 188 ms   | 364 / 373 ms    | 243 / 255 ms     | 207 / 226 ms   |
| 1-page invoice, 10 Mbit/s                   | 615 / 621 ms   | 287 / 302 ms    | 787 / 793 ms     | 671 / 674 ms   |
| 100-page text report, 10 Mbit/s             | 661 / 666 ms   | 456 / 471 ms    | 974 / 980 ms     | 858 / 866 ms   |
| 500-page statement, 10 Mbit/s               | 750 / 758 ms   | 1552 / 1570 ms  | 1117 / 1120 ms   | 1002 / 1006 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1164 / 1186 ms | 780 / 802 ms    | 1424 / 1434 ms   | 1318 / 1323 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 564 / 567 ms   | –               | 705 / 710 ms     | 604 / 611 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 684 / 703 ms   | –               | 1035 / 1051 ms   | 936 / 943 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 174 / 194 ms   | 289 / 307 ms    | 261 / 274 ms     | 222 / 225 ms   |
| 500-page statement, 10 Mbit/s, second visit | 392 / 402 ms   | 1545 / 1554 ms  | 581 / 593 ms     | 542 / 558 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.8 / 5.0 ms   | 6.7 / 6.7 ms   |
| 100-page text report, 200%            | 10.9 / 11.3 ms | 9.7 / 9.9 ms   |
| 500-page statement, 100%              | 4.5 / 4.5 ms   | 6.7 / 6.8 ms   |
| 500-page statement, 200%              | 10.7 / 10.9 ms | 9.1 / 9.5 ms   |
| 100-page text report by pdfmake, 100% | 7.3 / 7.5 ms   | 11.2 / 12.0 ms |
| 100-page text report by pdfmake, 200% | 13.9 / 14.1 ms | 14.2 / 14.7 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

### Viewer projection

The tables above keep the published v1.4.0 run, so that the speed of a runner does not look like a change. Both releases of RentnerPDF opened and drew every PDF in turns on one runner. Each figure of RentnerPDF is multiplied by the ratio between the published and the re-measured v1.4.0 median of its row. Chromium, React-PDF and PDF.js keep their [published v1.4.0 figures](https://github.com/RentnerKev/RentnerPDF/actions/runs/52516099063) while their versions are the same; otherwise the factor of the row applies to them as well. The viewer samples hold what this run measured for all of them.

| Median                                         | Published v1.4.0 | Re-measured v1.4.0 | Factor | Measured candidate | Projected candidate |
| ---------------------------------------------- | ---------------- | ------------------ | ------ | ------------------ | ------------------- |
| 1-page invoice                                 | 152 ms           | 205 ms             | ×0.745 | 202 ms             | 150 ms              |
| 100-page text report                           | 173 ms           | 223 ms             | ×0.776 | 229 ms             | 178 ms              |
| 500-page statement                             | 192 ms           | 256 ms             | ×0.751 | 261 ms             | 196 ms              |
| 100-page text report by pdfmake                | 181 ms           | 267 ms             | ×0.678 | 271 ms             | 184 ms              |
| 1-page invoice, 10 Mbit/s                      | 613 ms           | 633 ms             | ×0.970 | 634 ms             | 615 ms              |
| 100-page text report, 10 Mbit/s                | 660 ms           | 685 ms             | ×0.964 | 686 ms             | 661 ms              |
| 500-page statement, 10 Mbit/s                  | 750 ms           | 792 ms             | ×0.947 | 792 ms             | 750 ms              |
| 100-page text report by pdfmake, 10 Mbit/s     | 1164 ms          | 1205 ms            | ×0.966 | 1205 ms            | 1164 ms             |
| 1-page invoice, 10 Mbit/s, preload hint        | 552 ms           | 556 ms             | ×0.993 | 568 ms             | 564 ms              |
| 500-page statement, 10 Mbit/s, preload hint    | 679 ms           | 715 ms             | ×0.950 | 720 ms             | 684 ms              |
| 1-page invoice, 10 Mbit/s, second visit        | 179 ms           | 214 ms             | ×0.835 | 208 ms             | 174 ms              |
| 500-page statement, 10 Mbit/s, second visit    | 394 ms           | 437 ms             | ×0.901 | 435 ms             | 392 ms              |
| Drawing: 100-page text report, 100%            | 4.9 ms           | 6.6 ms             | ×0.738 | 6.6 ms             | 4.8 ms              |
| Drawing: 100-page text report, 200%            | 11.0 ms          | 14.7 ms            | ×0.751 | 14.5 ms            | 10.9 ms             |
| Drawing: 500-page statement, 100%              | 4.6 ms           | 6.2 ms             | ×0.731 | 6.1 ms             | 4.5 ms              |
| Drawing: 500-page statement, 200%              | 10.6 ms          | 14.0 ms            | ×0.761 | 14.1 ms            | 10.7 ms             |
| Drawing: 100-page text report by pdfmake, 100% | 7.3 ms           | 10.2 ms            | ×0.719 | 10.1 ms            | 7.3 ms              |
| Drawing: 100-page text report by pdfmake, 200% | 13.9 ms          | 18.8 ms            | ×0.743 | 18.7 ms            | 13.9 ms             |

[Viewer samples](../benchmarks/references/viewer.json)

## README projection

The README table keeps the published v1.4.0 values. Each figure in a focus area is multiplied by the ratio between the published and the re-measured v1.4.0 figure: the first factor scales throughput or time, the second peak RSS or server throughput. The same factors apply to v1.5.0, pdfmake and React-PDF, so the change between releases is the change measured on one runner. The published v1.4.0 values were themselves projected onto the published v1.3.3 run. [Published v1.4.0 results](https://github.com/RentnerKev/RentnerPDF/blob/e7deaa9306151b9b84fb83e3082c8456de756ca5/README.md#performance)

| Focus area                                          | Published v1.4.0         | Re-measured v1.4.0       | Factors        | Projected v1.5.0         |
| --------------------------------------------------- | ------------------------ | ------------------------ | -------------- | ------------------------ |
| 10,000 invoices, 4 concurrent renders               | 1858.2 docs/s, 127.4 MiB | 1507.8 docs/s, 136.4 MiB | ×1.232, ×0.934 | 1822.8 docs/s, 132.5 MiB |
| HTTP invoice server, timer drift p99                | 0.93 ms at 3861.5 PDFs/s | 1.49 ms at 3412.5 PDFs/s | ×0.624, ×1.132 | 0.93 ms at 3785.3 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 248.6 ms, 318.2 MiB      | 199.7 ms, 304.5 MiB      | ×1.245, ×1.045 | 254.4 ms, 313.4 MiB      |
| 100-page text report                                | 31.4 ms, 184.2 MiB       | 25.0 ms, 178.8 MiB       | ×1.254, ×1.030 | 32.5 ms, 188.3 MiB       |

## Measurement environments

| Scenarios      | Runner image or OS     | Architecture | CPU                                                 | RAM       | Runtimes                   | v1.4.0 (UTC) | v1.5.0 (UTC) |
| -------------- | ---------------------- | ------------ | --------------------------------------------------- | --------- | -------------------------- | ------------ | ------------ |
| S1, S2, S3, S5 | ubuntu26 20261220.41.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |
| S4             | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |
| S6, S7         | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |
| S8, S9         | ubuntu26 20261214.36.1 | x64          | INTEL(R) XEON(R) PLATINUM 8573C (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |
| S11            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |
| S12            | ubuntu26 20261220.41.1 | x64          | AMD EPYC 9V45 96-Core Processor (4 available cores) | 15.61 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |
| S13            | ubuntu26 20261214.36.1 | x64          | Intel(R) Xeon(R) 6975P-C (4 available cores)        | 15.33 GiB | Node.js 24.23.0, Bun 1.5.0 | 2027-01-01   | 2027-01-01   |

## Reproduce the report

The [Benchmark report workflow](../.github/workflows/benchmark-report.yml) builds both source revisions and measures each pair with the candidate’s benchmark harness. The `benchmark-report` artifact contains the report, its raw results and the updated README. To regenerate them from the paired measurement artifacts, run these commands from the repository root.

```sh
gh run download 53141059459 --pattern 'benchmark-results-*' --dir benchmark-results
bun install --frozen-lockfile && bun run bench:install
bun run bench:publish benchmark-results/* --readme README.md
```
