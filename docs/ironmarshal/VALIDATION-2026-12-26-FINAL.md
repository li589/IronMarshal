# IronMarshal 96 格矩阵确认复测（2026-12-26，M4j 合并后）

## 结论

**标红清零。** `--adaptive` 标红 0 格，`--adaptive --faction` 标红 0 格（含敏感性 24 格）。
红线沿用决策包预先写死标准：任一格到达比关低 >10%，或请求（path_batch waiting）比关高 >50%，即标红。

- 基线代码：main `474c14db57`（PR #21，含 M4j `fe27739f73`）。
- 矩阵 96/96 格完成，exit 全 0。每格 3600 tick，种子 `0x5EED0001`。
- 坐标沿用 2026-12-26 M4g 矩阵：桥图 6 张敌/友 × 关/adaptive/adaptive+faction = 36；march 3 图 × 400/2000 × 三配置 = 18；flat80/120/160 敌/友 × 三配置 = 18；敏感性 density 25/27 + clear 5/7 × adaptive/faction = 24。
- 原始 CSV 与日志在开发机 `target/validation-final/`（不进仓库）。

## 最接近红线的格（均未标红）

| 格 | 指标 | 值 | 红线 |
|---|---|---|---|
| Hills 敌军 adaptive+faction | 请求 | 4539 vs 关 3088（+47%） | +50% |
| Death march400 adaptive+faction | 请求 | 10987 vs 关 7896（+39%） | +50% |
| Death march400 adaptive | 请求 | 10302 vs 关 7896（+30%） | +50% |
| Hills 敌军 adaptive | 请求 | 3792 vs 关 3088（+23%） | +50% |
| Potomac 敌军 adaptive / adaptive+faction | 到达 | 18 vs 关 20（-10%） | 低 >10% |

## 与上轮（VALIDATION-2026-12-26-M4G.md）对比的变化格

上轮标红 adaptive 1 格、adaptive+faction 2 格，本轮全部消除。实质变化（其余格到达/死亡/卡死/请求逐项相同，仅 hash 因机制状态变化而变）：

- **amazon 友军**（两配置）：到达 39→**90**，最终卡死 61→10，请求 8173→6069（M4i 分级老化）。
- **Hills 敌军 adaptive**：到达 75→**80**，flips 68→0，请求 8714→3792（M4h contested 冻结仲裁等）。
- **Hills 敌军 adaptive+faction**：到达 75→79，flips 68→0，请求 5084→4539。
- **Hills 友军**（两配置）：到达 63 不变，flips 402→**10**，请求 18442→15381；最终卡死 31→37、left_out 93→404（记账，见下）。
- **Death march400 adaptive+faction**：请求 14938→**10987**（M4j faction density cap 分级）。
- **Carville 友军**（两配置）：到达 45→43，卡死 44→47，请求 7479→7638（小幅回退，远高于关 25）。
- amazon 敌军 flips 7/8→4；Carville/BayOPigs/Potomac 敌军 flips 5/4/7/2→0；BayOPigs 友军请求 5386→5757；Potomac 友军请求 1712→1764。到达均不变。

## 非红线记账项

- 死亡：flat 敌军 adaptive 到达大涨的同时死亡 4→9~11（flat80 86→131 量级到达、死亡 10；flat120 死亡 11；flat160 死亡 9）；BayOPigs 敌军死亡 3→7（到达 95→92）。交火换到达的既有形态，未破红线。
- 帧均：adaptive+faction 多格 mean_ms 约为关的 1.5~1.7 倍（如 Potomac 敌军 0.89→1.45、Death400 0.69→1.18）；绝对值仍在毫秒量级，开发机同时有其他负载，帧均只作参考。
- Hills 友军 left_out 93→404、最终卡死 31→37：flips 治理的代价，到达不变。
- Bermuda march2000 请求约 195 万~201 万（两配置均低于关），Valley march 请求极低（场景退化，沿用上轮注记不计结论）。

## 默认开启前置清单（矩阵之外，仍未完成）

标红清零只满足 bench 红线一项。默认开启前仍需：

1. **兼容身份（联机同步）**：未实现。机制 opt-in 时不影响；默认开启前必须做，否则联机双方模拟分叉。设计需对齐上游新回放格式。
2. **车队所有权语义**：convoy 承诺期间单位归机制所有，玩家中途命令恢复时被覆盖。推荐改玩家新命令取消 yield（需 command epoch）。
3. **语义终定**：停火（M4e 版显式攻击永不覆盖，待确认接受）；定价分流默认候选带 `--faction` 只数友军（本轮代价已量化：标红清零，flat 敌军到达低于 adaptive 但仍高于关）；敌军桥停火换到达取舍。

## 全表

| id | config | arrived | dead | final_stuck | flips | waiting | left_out | mean_ms | final_hash |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| amazon-enemy-off | off | 93 | 3 | 4 | - | 3757 | 4 | 0.35 | `064a816dd0bdb212` |
| amazon-enemy-adaptive | adaptive | 90 | 5 | 5 | 4 | 3689 | 4 | 0.40 | `0c6f692e83c024f1` |
| amazon-enemy-adaptivefaction | adaptive+faction | 92 | 3 | 5 | 4 | 3821 | 1 | 0.46 | `6a87125967c221ab` |
| amazon-allied-off | off | 1 | 0 | 64 | - | 28608 | 0 | 0.45 | `0ff3900ac58fb2a2` |
| amazon-allied-adaptive | adaptive | 90 | 0 | 10 | 38 | 6069 | 18 | 0.46 | `c8b36362649728df` |
| amazon-allied-adaptivefaction | adaptive+faction | 90 | 0 | 10 | 38 | 6069 | 18 | 0.49 | `c8b36362649728df` |
| Carville-enemy-off | off | 37 | 23 | 40 | - | 9406 | 285 | 0.45 | `7c42e976af1b8929` |
| Carville-enemy-adaptive | adaptive | 37 | 23 | 40 | 0 | 9406 | 285 | 0.57 | `7e872fa5c5143b46` |
| Carville-enemy-adaptivefaction | adaptive+faction | 37 | 23 | 40 | 0 | 9406 | 285 | 0.60 | `7e872fa5c5143b46` |
| Carville-allied-off | off | 25 | 0 | 65 | - | 21994 | 953 | 0.52 | `1b42fd464f023291` |
| Carville-allied-adaptive | adaptive | 43 | 0 | 47 | 7 | 7638 | 220 | 0.65 | `04a84bd4bd98b114` |
| Carville-allied-adaptivefaction | adaptive+faction | 43 | 0 | 47 | 7 | 7638 | 220 | 0.62 | `04a84bd4bd98b114` |
| Deadman-enemy-off | off | 68 | 2 | 30 | - | 2823 | 5 | 0.27 | `50abf96166d31661` |
| Deadman-enemy-adaptive | adaptive | 68 | 2 | 30 | 0 | 2823 | 5 | 0.32 | `6a166eb41c6e5537` |
| Deadman-enemy-adaptivefaction | adaptive+faction | 68 | 2 | 30 | 0 | 2823 | 5 | 0.38 | `6a166eb41c6e5537` |
| Deadman-allied-off | off | 66 | 0 | 34 | - | 3236 | 37 | 0.24 | `a2fe844c61bd3381` |
| Deadman-allied-adaptive | adaptive | 66 | 0 | 34 | 0 | 3236 | 37 | 0.29 | `71ca14343c623768` |
| Deadman-allied-adaptivefaction | adaptive+faction | 66 | 0 | 34 | 0 | 3236 | 37 | 0.34 | `71ca14343c623768` |
| Hills-enemy-off | off | 80 | 8 | 12 | - | 3088 | 18 | 0.32 | `0bb800cfbfa48466` |
| Hills-enemy-adaptive | adaptive | 80 | 7 | 13 | 0 | 3792 | 23 | 0.39 | `bbf2510d0f01b863` |
| Hills-enemy-adaptivefaction | adaptive+faction | 79 | 8 | 13 | 0 | 4539 | 71 | 0.46 | `4b38d43a16ee6e0c` |
| Hills-allied-off | off | 4 | 0 | 96 | - | 30538 | 41 | 0.38 | `d1688c05b7ba543d` |
| Hills-allied-adaptive | adaptive | 63 | 0 | 37 | 10 | 15381 | 404 | 0.59 | `8aedad88650b0ac8` |
| Hills-allied-adaptivefaction | adaptive+faction | 63 | 0 | 37 | 10 | 15381 | 404 | 0.64 | `8aedad88650b0ac8` |
| BayOPigs-enemy-off | off | 95 | 3 | 2 | - | 3374 | 1 | 0.40 | `e9dac7df8fbd5f9f` |
| BayOPigs-enemy-adaptive | adaptive | 92 | 7 | 1 | 0 | 3940 | 1 | 0.47 | `26026af91e4d60ff` |
| BayOPigs-enemy-adaptivefaction | adaptive+faction | 92 | 7 | 1 | 0 | 3695 | 0 | 0.54 | `2b3cdba8e0b291b6` |
| BayOPigs-allied-off | off | 3 | 0 | 75 | - | 33766 | 0 | 0.50 | `a197f1dfef0d1ea2` |
| BayOPigs-allied-adaptive | adaptive | 99 | 0 | 1 | 2 | 5757 | 51 | 0.45 | `5d0d502572399201` |
| BayOPigs-allied-adaptivefaction | adaptive+faction | 99 | 0 | 1 | 2 | 5757 | 51 | 0.52 | `5d0d502572399201` |
| Potomac-enemy-off | off | 20 | 6 | 74 | - | 26124 | 2472 | 0.89 | `3f9a6226fb213b17` |
| Potomac-enemy-adaptive | adaptive | 18 | 8 | 68 | 0 | 26354 | 2547 | 1.12 | `7ddebf172a4a4f27` |
| Potomac-enemy-adaptivefaction | adaptive+faction | 18 | 4 | 73 | 0 | 27533 | 3436 | 1.45 | `7a59d365e689ba33` |
| Potomac-allied-off | off | 0 | 0 | 79 | - | 23189 | 1 | 0.87 | `faedd0f1589071f3` |
| Potomac-allied-adaptive | adaptive | 74 | 0 | 26 | 2 | 1764 | 0 | 0.47 | `fedfe33415b0c92c` |
| Potomac-allied-adaptivefaction | adaptive+faction | 74 | 0 | 26 | 2 | 1764 | 0 | 0.51 | `fedfe33415b0c92c` |
| Bermuda-march400-off | off | - | - | - | - | 3035 | 471 | 0.85 | `be351128833bf711` |
| Bermuda-march400-adaptive | adaptive | - | - | - | 0 | 3262 | 690 | 0.95 | `6887f44a205e078e` |
| Bermuda-march400-adaptivefaction | adaptive+faction | - | - | - | 0 | 3299 | 701 | 0.99 | `67b53074bc9139a6` |
| Bermuda-march2000-off | off | - | - | - | - | 2008886 | 2003773 | 4.98 | `20b596589ea11986` |
| Bermuda-march2000-adaptive | adaptive | - | - | - | 0 | 1950260 | 1945215 | 7.07 | `f3fe69fc2b65e6ea` |
| Bermuda-march2000-adaptivefaction | adaptive+faction | - | - | - | 0 | 1958449 | 1953400 | 7.02 | `89af87d0ae6b0672` |
| Death-march400-off | off | - | - | - | - | 7896 | 0 | 0.69 | `dad7b492898b23fa` |
| Death-march400-adaptive | adaptive | - | - | - | 0 | 10302 | 6 | 0.81 | `6c1cc1e1ecd6a9a7` |
| Death-march400-adaptivefaction | adaptive+faction | - | - | - | 0 | 10987 | 0 | 1.18 | `65920586429522bd` |
| Death-march2000-off | off | - | - | - | - | 388074 | 280617 | 2.97 | `2f0564cb3d487924` |
| Death-march2000-adaptive | adaptive | - | - | - | 0 | 308171 | 196487 | 3.06 | `26fddd863c00e3b7` |
| Death-march2000-adaptivefaction | adaptive+faction | - | - | - | 0 | 318122 | 206174 | 4.42 | `25e9320b8e2c815c` |
| Valley-march400-off | off | - | - | - | - | 200 | 0 | 0.33 | `70d0c58ff2851d81` |
| Valley-march400-adaptive | adaptive | - | - | - | 0 | 200 | 0 | 0.41 | `20246ded4894ca63` |
| Valley-march400-adaptivefaction | adaptive+faction | - | - | - | 0 | 200 | 0 | 0.56 | `20246ded4894ca63` |
| Valley-march2000-off | off | - | - | - | - | 4 | 0 | 1.02 | `1aeac884e3645195` |
| Valley-march2000-adaptive | adaptive | - | - | - | 0 | 4 | 0 | 1.40 | `3de12a946e48902d` |
| Valley-march2000-adaptivefaction | adaptive+faction | - | - | - | 0 | 4 | 0 | 1.46 | `3de12a946e48902d` |
| flat80-enemy-off | off | 86 | 4 | 110 | - | 9497 | 792 | 0.28 | `284f4bb5118fcbfa` |
| flat80-enemy-adaptive | adaptive | 131 | 10 | 59 | 0 | 8070 | 1592 | 0.38 | `5cf091ec8665df2f` |
| flat80-enemy-adaptivefaction | adaptive+faction | 111 | 10 | 79 | 0 | 8237 | 1384 | 0.43 | `2ccb32feeb40e315` |
| flat80-allied-off | off | 111 | 0 | 89 | - | 11713 | 18 | 0.25 | `12cc970ea023663a` |
| flat80-allied-adaptive | adaptive | 121 | 0 | 79 | 0 | 8394 | 129 | 0.31 | `2dfe0e4629d2d956` |
| flat80-allied-adaptivefaction | adaptive+faction | 121 | 0 | 79 | 0 | 8394 | 129 | 0.36 | `2dfe0e4629d2d956` |
| flat120-enemy-off | off | 84 | 4 | 112 | - | 8874 | 809 | 0.30 | `cd280674714a981d` |
| flat120-enemy-adaptive | adaptive | 135 | 11 | 54 | 0 | 8910 | 1700 | 0.41 | `b0b3d79019263929` |
| flat120-enemy-adaptivefaction | adaptive+faction | 106 | 6 | 88 | 0 | 7935 | 1389 | 0.48 | `ef956c658ae7277f` |
| flat120-allied-off | off | 108 | 0 | 92 | - | 11384 | 8 | 0.27 | `05b7624f35b68a07` |
| flat120-allied-adaptive | adaptive | 121 | 0 | 79 | 0 | 8393 | 129 | 0.33 | `8a22452fac9fd7e1` |
| flat120-allied-adaptivefaction | adaptive+faction | 121 | 0 | 79 | 0 | 8393 | 129 | 0.42 | `8a22452fac9fd7e1` |
| flat160-enemy-off | off | 79 | 4 | 117 | - | 9046 | 807 | 0.33 | `8c2af453db3918d5` |
| flat160-enemy-adaptive | adaptive | 142 | 9 | 49 | 0 | 8580 | 1700 | 0.45 | `a19c5275fbcbf0dc` |
| flat160-enemy-adaptivefaction | adaptive+faction | 106 | 8 | 86 | 0 | 8142 | 1375 | 0.55 | `97d1055fa4088776` |
| flat160-allied-off | off | 111 | 0 | 89 | - | 11713 | 18 | 0.30 | `7bee1e6fe5e861b3` |
| flat160-allied-adaptive | adaptive | 121 | 0 | 79 | 0 | 8394 | 129 | 0.37 | `45cc77ad966565af` |
| flat160-allied-adaptivefaction | adaptive+faction | 121 | 0 | 79 | 0 | 8394 | 129 | 0.48 | `45cc77ad966565af` |
| flat120-enemy-density25 | adaptive-density25 | 116 | 6 | 78 | 0 | 8745 | 1651 | 0.41 | `31cb0edc5c1fb41a` |
| flat120-enemy-density25-faction | adaptive+faction-density25 | 114 | 7 | 79 | 0 | 8531 | 1385 | 0.48 | `65f9757cad6aef6d` |
| flat120-enemy-density27 | adaptive-density27 | 130 | 8 | 62 | 0 | 9330 | 1869 | 0.41 | `6f8a6e9855ca4b4d` |
| flat120-enemy-density27-faction | adaptive+faction-density27 | 127 | 7 | 66 | 0 | 8853 | 1481 | 0.49 | `bd18251b65db849e` |
| flat160-enemy-density25 | adaptive-density25 | 116 | 7 | 77 | 0 | 8175 | 1648 | 0.44 | `b432027915b04f06` |
| flat160-enemy-density25-faction | adaptive+faction-density25 | 115 | 4 | 81 | 0 | 8091 | 1376 | 0.54 | `3806a8c61e4bead2` |
| flat160-enemy-density27 | adaptive-density27 | 128 | 5 | 67 | 0 | 8446 | 1839 | 0.44 | `b0dff0023cd154dd` |
| flat160-enemy-density27-faction | adaptive+faction-density27 | 126 | 6 | 68 | 0 | 8502 | 1484 | 0.57 | `9cc7ee37c25d7f26` |
| Potomac-enemy-clear5 | adaptive-clear5 | 18 | 8 | 68 | 0 | 26354 | 2547 | 1.16 | `f4fb79c5a1715675` |
| Potomac-enemy-clear5-faction | adaptive+faction-clear5 | 18 | 4 | 73 | 0 | 27533 | 3436 | 1.38 | `bac0c6bf7578f009` |
| Potomac-enemy-clear7 | adaptive-clear7 | 18 | 8 | 68 | 0 | 26354 | 2547 | 1.14 | `d4e853295e2b1b96` |
| Potomac-enemy-clear7-faction | adaptive+faction-clear7 | 18 | 4 | 73 | 0 | 27533 | 3436 | 1.38 | `a52c9edf8e027e0b` |
| Potomac-allied-clear5 | adaptive-clear5 | 74 | 0 | 26 | 2 | 1764 | 0 | 0.41 | `c385d3f9aa178a6f` |
| Potomac-allied-clear5-faction | adaptive+faction-clear5 | 74 | 0 | 26 | 2 | 1764 | 0 | 0.48 | `c385d3f9aa178a6f` |
| Potomac-allied-clear7 | adaptive-clear7 | 74 | 0 | 26 | 2 | 1764 | 0 | 0.41 | `b8a81d85181ba7ca` |
| Potomac-allied-clear7-faction | adaptive+faction-clear7 | 74 | 0 | 26 | 2 | 1764 | 0 | 0.48 | `b8a81d85181ba7ca` |
| Deadman-enemy-clear5 | adaptive-clear5 | 68 | 2 | 30 | 0 | 2823 | 5 | 0.32 | `6b8148888d36575e` |
| Deadman-enemy-clear5-faction | adaptive+faction-clear5 | 68 | 2 | 30 | 0 | 2823 | 5 | 0.37 | `6b8148888d36575e` |
| Deadman-enemy-clear7 | adaptive-clear7 | 68 | 2 | 30 | 0 | 2823 | 5 | 0.32 | `5cba80aa4632977a` |
| Deadman-enemy-clear7-faction | adaptive+faction-clear7 | 68 | 2 | 30 | 0 | 2823 | 5 | 0.37 | `5cba80aa4632977a` |
| Deadman-allied-clear5 | adaptive-clear5 | 66 | 0 | 34 | 0 | 3236 | 37 | 0.29 | `fe874382dadd6f55` |
| Deadman-allied-clear5-faction | adaptive+faction-clear5 | 66 | 0 | 34 | 0 | 3236 | 37 | 0.34 | `fe874382dadd6f55` |
| Deadman-allied-clear7 | adaptive-clear7 | 66 | 0 | 34 | 0 | 3236 | 37 | 0.30 | `432535413ef24f2a` |
| Deadman-allied-clear7-faction | adaptive+faction-clear7 | 66 | 0 | 34 | 0 | 3236 | 37 | 0.34 | `432535413ef24f2a` |
