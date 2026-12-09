# Pass efficiency (derived counters)

Source: counters_merged2.csv, 8731 commands, 30.10 ms sampled (commands timed one at a time, so tiny commands look costlier than in the overlapped frame). Peak taken as 800 GB/s (RX 7900 XT DRAM). Bytes are L2 traffic to/from memory.

| class | ms | share | commands |
|---|---:|---:|---:|
| <150 GB/s, memory unit busy <60%, >=20 us | 8.98 | 30% | 98 |
| <150 GB/s, memory unit busy <60%, <20 us | 8.93 | 30% | 7067 |
| <150 GB/s, memory unit busy >=60%, >=20 us | 4.28 | 14% | 48 |
| >=50% of peak, memory unit busy >=60%, >=20 us | 2.42 | 8% | 77 |
| 19-50%, memory unit busy >=60%, >=20 us | 1.73 | 6% | 24 |
| 19-50%, memory unit busy <60%, >=20 us | 1.01 | 3% | 10 |
| >=50% of peak, memory unit busy <60%, <20 us | 0.84 | 3% | 838 |
| >=50% of peak, memory unit busy >=60%, <20 us | 0.72 | 2% | 71 |
| 19-50%, memory unit busy <60%, <20 us | 0.61 | 2% | 454 |
| 19-50%, memory unit busy >=60%, <20 us | 0.26 | 1% | 17 |
| <150 GB/s, memory unit busy >=60%, <20 us | 0.21 | 1% | 23 |
| >=50% of peak, memory unit busy <60%, >=20 us | 0.12 | 0% | 4 |

| kind | pipeline | commands | ms | read MB | write MB | GB/s | % peak | mem busy | tex busy | CS busy | L0 hit | L2 hit |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| copies | copies | 1529 | 5.656 | 1368.4 | 1502.4 | 508 | 63 | 51 | 51 | 47 | 3 | 41 |
| compute | unnamed | 74 | 5.138 | 580.2 | 175.1 | 147 | 18 | 48 | 47 | 89 | 68 | 55 |
| compute | [compute 8bb272e763f76148] | 4 | 2.003 | 0.0 | 0.0 | 0 | 0 | 0 | 0 | 89 | 0 | 81 |
| compute | [compute f0c91b4d2578f5bf] | 2 | 1.348 | 1.0 | 22.1 | 17 | 2 | 91 | 91 | 92 | 42 | 49 |
| draw | [mesh 0e77ca0ac2c40d53, pixel 25c29d269d478607] | 1094 | 0.747 | 3.1 | 0.0 | 4 | 1 | 16 | 16 | 0 | 20 | 44 |
| clears | clears | 82 | 0.683 | 15.7 | 146.6 | 238 | 30 | 59 | 59 | 61 | 25 | 49 |
| ours | leila: argument clamp | 295 | 0.622 | 0.1 | 0.0 | 0 | 0 | 2 | 2 | 60 | 4 | 95 |
| ours | leila: card compare | 771 | 0.455 | 84.6 | 0.1 | 186 | 23 | 25 | 23 | 81 | 3 | 15 |
| draw | [mesh adc5c689b0552cc2, pixel 64ea0f3428db6a24-mask] | 4 | 0.343 | 0.1 | 0.2 | 1 | 0 | 38 | 54 | 0 | 81 | 55 |
| compute | [compute 84cab312955c0693] | 2 | 0.323 | 0.5 | 6.8 | 23 | 3 | 59 | 62 | 90 | 90 | 59 |
| compute | [compute 577248728544d74b] | 2 | 0.316 | 67.6 | 2.5 | 222 | 28 | 87 | 85 | 92 | 95 | 65 |
| compute | [compute 93cbd0fbe56c13e3] | 6 | 0.309 | 5.0 | 12.3 | 56 | 7 | 67 | 65 | 89 | 89 | 90 |
| draw | [vertex 1df91ec81a678fd0, pixel 2d0cace65bc05bb2] | 34 | 0.301 | 0.2 | 0.0 | 1 | 0 | 55 | 55 | 0 | 61 | 51 |
| compute | [compute 39f0e9aeb156a61c] | 2 | 0.280 | 2.6 | 9.1 | 42 | 5 | 47 | 47 | 60 | 75 | 79 |
| compute | [compute 6bb493a39685ddcc] | 2 | 0.268 | 23.0 | 3.8 | 100 | 12 | 48 | 48 | 91 | 35 | 29 |
| compute | [compute 488b12f581b37bfc] | 2 | 0.245 | 20.0 | 14.7 | 142 | 18 | 87 | 87 | 90 | 50 | 54 |
| draw | [mesh 06622a6e033dace8] | 132 | 0.238 | 0.5 | 0.0 | 2 | 0 | 4 | 4 | 0 | 55 | 56 |
| compute | [compute d9978c76c746d809] | 2 | 0.200 | 8.8 | 21.0 | 149 | 19 | 60 | 58 | 90 | 79 | 45 |
| draw | [mesh ef5409053e14aa82, pixel 94d281151ca58b4f] | 88 | 0.198 | 1.0 | 0.1 | 5 | 1 | 6 | 7 | 0 | 4 | 56 |
| compute | [compute 87bf9e3f2bf2f052] | 54 | 0.195 | 0.2 | 0.2 | 2 | 0 | 36 | 36 | 81 | 61 | 91 |
| compute | [compute 764ca63daec9c616] | 54 | 0.173 | 3.1 | 0.0 | 18 | 2 | 0 | 0 | 69 | 0 | 77 |
| compute | [compute 348e1e8c414c7eca] | 2 | 0.165 | 15.7 | 0.0 | 95 | 12 | 78 | 77 | 88 | 90 | 2 |
| compute | [compute 2f03a2df10503cef] | 2 | 0.164 | 0.0 | 46.6 | 285 | 36 | 79 | 78 | 89 | 61 | 84 |
| compute | [compute a3d1a26ad0c8c2cd] | 2 | 0.161 | 0.0 | 4.2 | 26 | 3 | 53 | 53 | 83 | 89 | 93 |
| compute | [compute ede59e0c382bd4d9] | 2 | 0.158 | 5.0 | 35.1 | 253 | 32 | 64 | 66 | 91 | 42 | 85 |
| draw | [mesh db875f50a166bd91] | 214 | 0.156 | 0.6 | 0.0 | 4 | 0 | 8 | 8 | 0 | 53 | 42 |
| compute | [compute 4edee813f2d43b22] | 10 | 0.154 | 9.8 | 2.5 | 80 | 10 | 47 | 47 | 86 | 91 | 78 |
| compute | [compute c89f7bd38af4f529] | 2 | 0.152 | 0.0 | 14.7 | 97 | 12 | 55 | 55 | 87 | 95 | 51 |
| draw | [vertex c5310733d58458c8, pixel 5460ce5f3b925eee] | 14 | 0.143 | 14.5 | 0.0 | 101 | 13 | 58 | 58 | 0 | 99 | 28 |
| compute | [compute bc6ca78d5425c179] | 2 | 0.140 | 3.6 | 25.8 | 210 | 26 | 54 | 54 | 88 | 38 | 77 |
| draw | [vertex e38865315b050ed9, pixel 62306a1922b106e8] | 188 | 0.131 | 1.0 | 0.0 | 8 | 1 | 23 | 23 | 0 | 74 | 59 |
| compute | [compute 51e19585b4753814] | 2 | 0.122 | 0.2 | 1.1 | 10 | 1 | 80 | 81 | 87 | 91 | 99 |
| compute | [compute a25ed0e3d4d521ba] | 20 | 0.121 | 37.0 | 17.2 | 447 | 56 | 40 | 40 | 81 | 44 | 89 |
| compute | [compute f133e35efed2a48a] | 2 | 0.120 | 0.0 | 0.0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| compute | [compute 34fb51b8a0312e82] | 2 | 0.119 | 0.0 | 0.0 | 0 | 0 | 0 | 0 | 91 | 0 | 99 |
| compute | [compute f22a76fcb967ee59] | 2 | 0.119 | 5.3 | 13.4 | 157 | 20 | 53 | 54 | 82 | 54 | 81 |
| compute | [compute 0c028454b58543f0] | 2 | 0.115 | 1.0 | 40.6 | 362 | 45 | 82 | 81 | 88 | 57 | 46 |
| compute | [compute 5c6224a6bc3a4066] | 2 | 0.109 | 4.2 | 0.1 | 39 | 5 | 87 | 87 | 90 | 0 | 55 |
| compute | [compute 8cb27ccf2d50c606] | 2 | 0.095 | 5.0 | 2.5 | 79 | 10 | 59 | 59 | 89 | 74 | 55 |
| draw | [mesh 9c21ed0b8e1a3435, pixel 1c3ed4599d089240] | 4 | 0.092 | 0.0 | 0.0 | 0 | 0 | 6 | 5 | 0 | 37 | 68 |
| compute | [compute 95988cc1e16f1d89] | 9 | 0.090 | 0.0 | 0.1 | 1 | 0 | 4 | 4 | 86 | 98 | 96 |
| compute | [compute 8dd8d739047fe557] | 12 | 0.089 | 23.9 | 1.0 | 281 | 35 | 40 | 38 | 79 | 0 | 11 |
| compute | [compute bad01f53f53248e5] | 2 | 0.088 | 0.1 | 1.2 | 14 | 2 | 68 | 68 | 89 | 92 | 95 |
| compute | [compute fd46520032208bed] | 2 | 0.086 | 0.0 | 0.5 | 6 | 1 | 11 | 11 | 89 | 27 | 94 |
| compute | [compute 26b8bbb2e7ae4dc6] | 2 | 0.083 | 0.0 | 0.3 | 4 | 1 | 17 | 17 | 89 | 100 | 84 |
| compute | [compute 68029c67dca01425] | 2 | 0.082 | 15.7 | 7.4 | 281 | 35 | 76 | 76 | 87 | 85 | 16 |
| compute | [compute 42683eebec081520] | 2 | 0.081 | 1.0 | 5.6 | 81 | 10 | 82 | 78 | 86 | 63 | 6 |
| compute | [compute 2dc602192abf6288] | 4 | 0.079 | 2.0 | 11.1 | 166 | 21 | 75 | 71 | 81 | 91 | 15 |
| draw | [vertex e2d6ef45c2cec159, pixel 00ae3e9b98a0ae26] | 2 | 0.079 | 24.7 | 0.6 | 321 | 40 | 81 | 81 | 0 | 0 | 39 |
| compute | [compute 5cf00dc39042edaf] | 2 | 0.072 | 1.0 | 0.0 | 14 | 2 | 75 | 75 | 90 | 27 | 90 |
| compute | [compute a1bf269d5b19f025] | 4 | 0.069 | 0.1 | 0.1 | 2 | 0 | 50 | 51 | 87 | 90 | 87 |
| compute | [compute 66d8f8f6a74feddb] | 2 | 0.068 | 15.1 | 0.1 | 226 | 28 | 82 | 82 | 90 | 21 | 40 |
| compute | [compute 78f54f95839e3adf] | 2 | 0.067 | 1.0 | 5.1 | 92 | 12 | 67 | 66 | 84 | 85 | 85 |
| draw | [mesh f0c7efd2aceb2aaa, pixel 7d85c9cab3c80721] | 12 | 0.066 | 0.0 | 0.0 | 0 | 0 | 5 | 5 | 0 | 21 | 78 |
| compute | [compute 0a5ecfee6b79e13b] | 2 | 0.065 | 0.1 | 0.0 | 2 | 0 | 64 | 64 | 88 | 73 | 92 |
| compute | [compute 117143a278e9a631] | 2 | 0.064 | 8.0 | 30.0 | 593 | 74 | 75 | 75 | 87 | 13 | 71 |
| compute | [compute e622b718b6d9b057] | 2 | 0.063 | 0.0 | 0.0 | 0 | 0 | 2 | 3 | 89 | 14 | 82 |
| compute | [compute 9146291b38ea9ce1] | 108 | 0.061 | 0.0 | 2.8 | 47 | 6 | 6 | 5 | 50 | 0 | 53 |
| compute | [compute cb6adcc6da2613ff] | 2 | 0.060 | 0.0 | 0.0 | 0 | 0 | 0 | 0 | 89 | 0 | 99 |
| compute | [compute ffdb43445541c981] | 2 | 0.059 | 0.0 | 0.0 | 0 | 0 | 0 | 0 | 89 | 0 | 99 |
