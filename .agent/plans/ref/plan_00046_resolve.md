# Plan 46 · Deferred MSAA resolve timings

[Method and decision](../archive/plan_00046_enhanced_outlines.md#6c1-method) · [Instrumentation](plan_00046_resolve.patch)

Paused 274-model vanilla roster on a GeForce RTX 5070 Ti, driver 617.42. Close, full and partial reported 2, 274 and 211 actors. Both glows were active. Each cell averages two 120-frame medians / p95s, computed per interval before rounding. The GPU scope starts immediately before opaque Standard presentation and ends after the glow pass. Host times cover complete serial app updates in separate runs.

GPU order was current → deferred → deferred → current. Host order was deferred → current → current → deferred. Positive savings mean a shorter GPU interval. GPU columns use µs and host columns use ms.

| View | Scene | Current GPU | Deferred GPU | Saved | Current host | Deferred host |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan High 4K | close | 820.3 / 1026.0 | 735.3 / 919.4 | 85.0 | 7.70 / 8.44 | 7.57 / 8.30 |
| Vulkan High 4K | full | 600.6 / 693.5 | 514.0 / 599.7 | 86.6 | 8.37 / 9.03 | 8.37 / 8.99 |
| Vulkan High 4K | partial | 670.3 / 844.3 | 578.0 / 763.4 | 92.3 | 13.26 / 14.00 | 13.03 / 13.75 |
| DX12 High 4K | close | 817.3 / 938.0 | 727.4 / 902.5 | 89.9 | 8.11 / 8.80 | 7.98 / 8.66 |
| DX12 High 4K | full | 581.8 / 756.0 | 501.2 / 585.1 | 80.6 | 8.76 / 9.50 | 8.68 / 9.35 |
| DX12 High 4K | partial | 659.1 / 839.6 | 573.7 / 728.6 | 85.4 | 14.32 / 15.00 | 14.23 / 14.88 |
| Vulkan Ultra 4K | close | 834.5 / 925.2 | 750.7 / 928.8 | 83.8 | 8.35 / 8.94 | 8.26 / 8.95 |
| Vulkan Ultra 4K | full | 609.7 / 691.5 | 524.5 / 617.3 | 85.1 | 8.30 / 8.97 | 8.41 / 9.05 |
| Vulkan Ultra 4K | partial | 663.1 / 844.4 | 571.3 / 743.0 | 91.8 | 9.10 / 9.78 | 9.24 / 9.87 |
| DX12 Ultra 4K | close | 839.1 / 1077.6 | 749.1 / 958.5 | 90.0 | 8.43 / 9.02 | 8.37 / 8.98 |
| DX12 Ultra 4K | full | 586.8 / 672.1 | 509.8 / 514.6 | 76.9 | 8.29 / 8.82 | 8.29 / 8.90 |
| DX12 Ultra 4K | partial | 649.1 / 894.0 | 565.8 / 787.8 | 83.3 | 9.15 / 9.78 | 9.05 / 9.58 |
| Vulkan High 1080p | close | 239.2 / 422.4 | 204.5 / 297.3 | 34.7 | 4.29 / 4.94 | 4.29 / 4.90 |
| Vulkan High 1080p | full | 190.3 / 192.6 | 169.6 / 172.5 | 20.7 | 4.27 / 4.84 | 4.10 / 4.71 |
| Vulkan High 1080p | partial | 215.9 / 218.1 | 194.8 / 209.7 | 21.1 | 5.47 / 6.00 | 5.46 / 6.01 |
| DX12 High 1080p | close | 276.1 / 479.6 | 238.0 / 415.2 | 38.1 | 5.13 / 5.78 | 5.02 / 5.69 |
| DX12 High 1080p | full | 194.1 / 200.2 | 177.9 / 182.3 | 16.2 | 4.45 / 5.12 | 4.64 / 5.26 |
| DX12 High 1080p | partial | 223.4 / 229.2 | 207.9 / 216.6 | 15.5 | 6.24 / 6.90 | 5.96 / 6.69 |
| Vulkan Ultra 1080p | close | 245.3 / 248.1 | 209.4 / 211.7 | 35.9 | 3.90 / 4.50 | 3.82 / 4.49 |
| Vulkan Ultra 1080p | full | 197.0 / 199.7 | 175.9 / 178.7 | 21.1 | 4.16 / 4.74 | 4.12 / 4.63 |
| Vulkan Ultra 1080p | partial | 210.9 / 297.0 | 193.9 / 200.8 | 17.0 | 4.37 / 4.97 | 4.36 / 4.97 |
| DX12 Ultra 1080p | close | 274.8 / 279.4 | 236.4 / 240.6 | 38.4 | 4.14 / 4.66 | 4.23 / 4.94 |
| DX12 Ultra 1080p | full | 193.4 / 196.5 | 178.7 / 181.5 | 14.7 | 4.33 / 4.95 | 4.42 / 5.08 |
| DX12 Ultra 1080p | partial | 211.5 / 218.8 | 198.2 / 207.1 | 13.2 | 4.50 / 5.16 | 4.56 / 5.28 |

## Host cross-checks

Reverse the host interval order for both DX12 1080p profiles, Vulkan Ultra 4K and DX12 High 4K. Keep these checks separate from the primary comparison.

| View | Scene | Current host (ms) | Deferred host (ms) |
| --- | --- | ---: | ---: |
| DX12 High 4K | close | 8.08 / 8.71 | 7.98 / 8.63 |
| DX12 High 4K | full | 8.76 / 9.41 | 8.71 / 9.34 |
| DX12 High 4K | partial | 14.31 / 14.97 | 14.22 / 14.80 |
| Vulkan Ultra 4K | close | 8.31 / 8.93 | 8.29 / 8.84 |
| Vulkan Ultra 4K | full | 8.36 / 9.06 | 8.17 / 9.03 |
| Vulkan Ultra 4K | partial | 8.96 / 9.72 | 8.75 / 9.44 |
| DX12 High 1080p | close | 4.95 / 5.48 | 4.84 / 5.47 |
| DX12 High 1080p | full | 4.25 / 4.90 | 4.33 / 4.94 |
| DX12 High 1080p | partial | 5.97 / 6.62 | 5.79 / 6.40 |
| DX12 Ultra 1080p | close | 4.12 / 4.69 | 4.04 / 4.69 |
| DX12 Ultra 1080p | full | 4.33 / 4.96 | 4.20 / 4.80 |
| DX12 Ultra 1080p | partial | 4.45 / 5.16 | 4.48 / 5.11 |

## DX12 High 1080p repeatability

The current renderer had a lower full-grid host median in the first two processes. Repeat each order once more. These are the extra runs alone.

| View | Scene | Current host (ms) | Deferred host (ms) |
| --- | --- | ---: | ---: |
| DX12 High 1080p current first | close | 5.15 / 5.70 | 4.94 / 5.54 |
| DX12 High 1080p current first | full | 4.51 / 5.10 | 4.50 / 5.26 |
| DX12 High 1080p current first | partial | 5.95 / 6.68 | 5.65 / 6.28 |
| DX12 High 1080p deferred first | close | 4.90 / 5.68 | 5.00 / 5.66 |
| DX12 High 1080p deferred first | full | 4.54 / 5.15 | 4.24 / 4.84 |
| DX12 High 1080p deferred first | partial | 5.66 / 6.28 | 5.77 / 6.35 |

Across all four processes the full-grid mean of interval medians moved from 4.438 to 4.427 ms. The corresponding p95 average moved from 5.066 to 5.077 ms. The direction varied by process. Keep the results as evidence of host variation. The GPU sequence measured 194.1 → 177.9 µs on this scene.
