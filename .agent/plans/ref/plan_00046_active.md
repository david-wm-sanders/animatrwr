# Plan 46 · Active selection costs

See [Stage 6B](../archive/plan_00046_enhanced_outlines.md#6b-method) for the fixture, supervision, repeat checks and conclusions. The main series used `832553c` with test-only instrumentation on an RTX 5070 Ti, driver 617.42. These are paused scenes with two, 274 or 211 visible actors. The two 4K Vulkan High repeats are reported separately in the plan.

## Serial host timing and storage

Host figures are ms per update. Each entry averages the two run medians or the two run p95 values. Read each group as **off / one / pair / 16 px pair**. Scratch is peak KiB reported for **one / pair / 16 px pair** in one view, including allocation granularity. Off was zero.

| Backend and view | Scene | Median | p95 | Scratch (KiB) |
| --- | --- | --- | --- | --- |
| Vulkan High 1080p | close | 4.76 / 5.00 / 4.99 / 5.07 | 5.56 / 6.19 / 6.16 / 6.09 | 1,582 / 3,459 / 3,493 |
| Vulkan High 1080p | full | 4.87 / 4.86 / 4.92 / 5.08 | 5.68 / 5.81 / 5.93 / 6.05 | 18 / 53 / 89 |
| Vulkan High 1080p | partial | 6.24 / 6.19 / 6.25 / 6.42 | 7.39 / 7.40 / 7.45 / 7.71 | 133 / 375 / 377 |
| DX12 High 1080p | close | 5.42 / 5.64 / 5.68 / 5.64 | 6.46 / 6.62 / 6.65 / 6.67 | 1,664 / 3,648 / 3,712 |
| DX12 High 1080p | full | 4.82 / 5.05 / 5.03 / 4.95 | 5.74 / 5.89 / 6.30 / 5.81 | 128 / 256 / 256 |
| DX12 High 1080p | partial | 6.43 / 6.60 / 6.64 / 6.61 | 7.37 / 7.65 / 7.64 / 7.67 | 256 / 576 / 576 |
| Vulkan Ultra 1080p | close | 4.15 / 4.27 / 4.37 / 4.44 | 5.20 / 5.38 / 5.26 / 5.48 | 1,582 / 3,459 / 3,493 |
| Vulkan Ultra 1080p | full | 4.48 / 4.69 / 4.78 / 4.67 | 5.52 / 5.87 / 6.05 / 5.63 | 18 / 53 / 89 |
| Vulkan Ultra 1080p | partial | 4.77 / 4.87 / 5.04 / 4.99 | 5.89 / 6.08 / 5.88 / 5.73 | 133 / 375 / 377 |
| DX12 Ultra 1080p | close | 4.98 / 4.96 / 5.09 / 5.14 | 6.11 / 6.11 / 6.21 / 6.53 | 1,664 / 3,648 / 3,712 |
| DX12 Ultra 1080p | full | 5.07 / 5.19 / 5.39 / 5.22 | 6.36 / 6.54 / 6.43 / 6.54 | 128 / 256 / 256 |
| DX12 Ultra 1080p | partial | 5.33 / 5.59 / 5.47 / 5.46 | 6.57 / 6.62 / 6.65 / 6.71 | 256 / 576 / 576 |
| Vulkan High 4K | close | 8.14 / 8.34 / 8.49 / 8.36 | 9.20 / 10.00 / 10.24 / 9.66 | 5,822 / 12,541 / 12,554 |
| Vulkan High 4K | full | 8.91 / 9.28 / 9.38 / 9.35 | 10.06 / 10.57 / 10.60 / 10.44 | 41 / 123 / 165 |
| Vulkan High 4K | partial | 14.09 / 14.27 / 14.56 / 14.31 | 15.39 / 15.94 / 16.01 / 15.67 | 385 / 1,077 / 1,094 |
| DX12 High 4K | close | 8.42 / 8.90 / 9.03 / 8.94 | 9.66 / 10.15 / 10.21 / 10.30 | 5,888 / 12,736 / 12,736 |
| DX12 High 4K | full | 9.56 / 9.78 / 9.83 / 10.09 | 10.96 / 10.94 / 11.12 / 11.57 | 128 / 256 / 384 |
| DX12 High 4K | partial | 16.93 / 17.56 / 18.00 / 17.90 | 18.77 / 19.01 / 19.90 / 19.22 | 512 / 1,280 / 1,280 |
| Vulkan Ultra 4K | close | 8.48 / 8.89 / 8.97 / 9.06 | 9.50 / 9.78 / 10.06 / 10.21 | 5,822 / 12,541 / 12,554 |
| Vulkan Ultra 4K | full | 8.62 / 8.74 / 8.88 / 8.88 | 9.56 / 9.71 / 9.69 / 9.70 | 41 / 123 / 165 |
| Vulkan Ultra 4K | partial | 9.37 / 9.69 / 9.76 / 9.62 | 10.36 / 10.55 / 10.70 / 10.44 | 385 / 1,077 / 1,094 |
| DX12 Ultra 4K | close | 8.03 / 8.35 / 8.53 / 8.71 | 8.65 / 9.08 / 9.17 / 9.47 | 5,888 / 12,736 / 12,736 |
| DX12 Ultra 4K | full | 8.24 / 8.44 / 8.47 / 8.86 | 8.96 / 9.31 / 9.32 / 9.82 | 128 / 256 / 384 |
| DX12 Ultra 4K | partial | 9.49 / 9.37 / 9.38 / 9.33 | 10.37 / 10.11 / 10.19 / 10.11 | 512 / 1,280 / 1,280 |

## Profiled GPU stages

GPU times are µs. Each total is the median of sums from the same frame. For the default pair, show p95 and the medians of seed, all four jumps, horizontal blur, vertical blur and composition. The last columns subtract the single-owner and ordered pair medians respectively from the wide C2 pair. These are separately instrumented dispatches and draws. Small differences can reflect timestamp precision, clock changes or run order.

| Backend and view | Scene | One / pair / 16 px pair | Pair p95 | Seed / jumps / H / V / compose | Second owner | Wide C2 |
| --- | --- | --- | ---: | --- | ---: | ---: |
| Vulkan High 1080p | close | 90.0 / 140.5 / 142.6 | 142.8 | 30.7 / 42.2 / 7.9 / 8.2 / 51.3 | +50.6 | +4.1 |
| Vulkan High 1080p | full | 58.6 / 91.6 / 92.4 | 93.2 | 14.3 / 36.9 / 6.7 / 7.4 / 26.4 | +33.0 | +0.8 |
| Vulkan High 1080p | partial | 59.6 / 94.7 / 95.0 | 96.5 | 14.8 / 37.1 / 6.7 / 7.4 / 28.4 | +35.1 | +1.0 |
| DX12 High 1080p | close | 86.9 / 137.6 / 140.9 | 151.6 | 42.8 / 31.5 / 3.6 / 3.8 / 55.6 | +50.7 | +4.5 |
| DX12 High 1080p | full | 42.8 / 64.0 / 65.0 | 66.3 | 6.1 / 24.8 / 2.6 / 2.6 / 27.6 | +21.2 | +0.5 |
| DX12 High 1080p | partial | 42.5 / 66.8 / 66.3 | 69.9 | 5.9 / 25.3 / 2.6 / 2.6 / 30.2 | +24.3 | +0.5 |
| Vulkan Ultra 1080p | close | 94.0 / 145.4 / 147.3 | 147.7 | 35.1 / 42.8 / 7.9 / 8.2 / 51.5 | +51.5 | +3.3 |
| Vulkan Ultra 1080p | full | 60.9 / 96.5 / 97.0 | 98.0 | 18.4 / 36.9 / 6.5 / 7.4 / 26.9 | +35.6 | +0.8 |
| Vulkan Ultra 1080p | partial | 61.7 / 97.8 / 98.3 | 99.8 | 17.7 / 37.1 / 6.4 / 7.4 / 28.9 | +36.1 | +0.6 |
| DX12 Ultra 1080p | close | 87.0 / 138.0 / 142.5 | 141.3 | 42.8 / 31.5 / 3.6 / 3.8 / 55.9 | +50.9 | +4.4 |
| DX12 Ultra 1080p | full | 44.8 / 66.6 / 67.3 | 68.4 | 8.2 / 24.8 / 2.6 / 2.6 / 28.2 | +21.8 | +0.8 |
| DX12 Ultra 1080p | partial | 44.5 / 70.1 / 69.4 | 71.9 | 9.0 / 25.3 / 2.6 / 2.6 / 30.5 | +25.6 | +0.8 |
| Vulkan High 4K | close | 270.7 / 381.4 / 382.5 | 1281.8 | 92.7 / 81.4 / 12.8 / 14.8 / 179.5 | +110.7 | +5.4 |
| Vulkan High 4K | full | 127.2 / 161.0 / 161.0 | 163.3 | 15.4 / 36.6 / 6.4 / 7.4 / 95.4 | +33.8 | +0.3 |
| Vulkan High 4K | partial | 138.9 / 178.4 / 179.5 | 181.2 | 17.2 / 37.6 / 6.9 / 7.7 / 109.1 | +39.6 | +1.5 |
| DX12 High 4K | close | 224.5 / 329.6 / 329.7 | 348.9 | 53.4 / 67.3 / 7.7 / 12.5 / 187.6 | +105.1 | +10.4 |
| DX12 High 4K | full | 105.2 / 128.0 / 127.7 | 130.3 | 5.9 / 25.3 / 2.6 / 2.6 / 91.6 | +22.8 | +1.3 |
| DX12 High 4K | partial | 123.9 / 154.6 / 155.9 | 351.0 | 8.4 / 27.9 / 2.8 / 3.1 / 111.6 | +30.7 | +1.7 |
| Vulkan Ultra 4K | close | 270.8 / 388.6 / 388.7 | 556.3 | 97.0 / 77.6 / 12.0 / 12.8 / 189.4 | +117.8 | +10.8 |
| Vulkan Ultra 4K | full | 128.8 / 164.7 / 163.7 | 166.9 | 19.2 / 36.4 / 6.4 / 7.7 / 95.2 | +36.0 | -0.1 |
| Vulkan Ultra 4K | partial | 141.1 / 181.0 / 181.0 | 197.1 | 20.2 / 37.9 / 6.9 / 7.7 / 108.5 | +39.9 | +0.3 |
| DX12 Ultra 4K | close | 229.4 / 326.7 / 329.0 | 331.5 | 56.8 / 68.9 / 8.2 / 15.1 / 177.9 | +97.3 | +4.9 |
| DX12 Ultra 4K | full | 105.0 / 128.8 / 128.3 | 130.0 | 7.2 / 25.3 / 2.6 / 2.6 / 91.1 | +23.8 | +0.8 |
| DX12 Ultra 4K | partial | 116.0 / 153.1 / 154.1 | 155.6 | 14.8 / 26.6 / 2.8 / 3.1 / 106.0 | +37.1 | +1.7 |

## Memory supervision

Peak sampled board growth above idle in MiB includes other processes. Each column shows the maximum across the corresponding runs.

| Backend and view | Host | GPU | Images |
| --- | ---: | ---: | ---: |
| Vulkan High 1080p | 745 | 736 | 734 |
| DX12 High 1080p | 697 | 697 | 697 |
| Vulkan Ultra 1080p | 1,003 | 1,001 | 990 |
| DX12 Ultra 1080p | 1,006 | 959 | 952 |
| Vulkan High 4K | 1,768 | 1,766 | 1,766 |
| DX12 High 4K | 1,804 | 1,983 | 1,778 |
| Vulkan Ultra 4K | 2,326 | 2,281 | 2,123 |
| DX12 Ultra 4K | 2,576 | 2,650 | 2,561 |
