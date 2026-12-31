# IronMarshal bench

`sim-bench` 加了 IronMarshal 自己的 `--scenario crossing` 受控对穿场景：
两个被动势力在 `--crossing-a x,y` 与 `--crossing-b x,y` 两端出生，全体移动
（非攻击移动）到对面中心。输出到达数（`--arrive-radius` 格内，默认 6）、
完成 tick、卡死量（未到达且 300 tick 未换格的单位，峰值与单位·tick 总量），
并复用上游的 `path_batch` 寻路统计与 `final_hash` 确定性校验。

坐标是等距菱形格 (rx, ry)，方图上两端沿 rx-ry 轴取点，不是屏幕横轴；
中心不在活地形附近会直接报错。

## 基线（2026-12-24，main d9dc3d0383，种子 0x5EED0001）

Death.mmx march，2 家 2000 坦克，3600 tick，`--return-at 1800`：
寻路请求 388,074，只答复 107,457，延后 280,617（72%），
A* 展开 1.65 亿步（urgency-1 重寻路占 82%），帧均 2.69ms，
final_hash `2f0564cb3d487924`。

flat120（`tools.scale_map --size 120`）crossing，
`--crossing-a 40,80 --crossing-b 80,40`，200 辆 MTNK，3600 tick：
到达 84/200，死亡 4，峰值卡死 112 且不再恢复（开阔平地对穿即死锁），
寻路请求 8,874，延后 809，展开 5,018,525 步，
final_hash `cd280674714a981d`。

以后寻路改动（M3 拥堵代价、M4 瓶颈调度）都跟这两组数字 A/B：
到达数与完成 tick 上升、卡死量与延后请求下降，才算有效。

零售桥地图（crossing 启动时打印 bridge_cluster 桥格簇，方便选两端）：

- BayOPigs.mmx 桥 110,135..113,151（宽桥），两端 111,128 ↔ 111,158，
  100 MTNK，3600 tick：到达 95/100，死亡 3，峰值卡死 5，
  final_hash `e9dac7df8fbd5f9f`。
- Potomac.mmx 桥 81,47..86,50（窄桥），两端 76,48 ↔ 91,48，
  100 MTNK，3600 tick：到达 20/100，死亡 6，峰值卡死 75，
  寻路请求 26,124，展开 3,277 万步，
  final_hash `3f9a6226fb213b17`。

宽桥基本通畅，窄桥对向即堵死——M4 瓶颈方向调度的靶场就是 Potomac 这组。

## M3 拥堵密度场扫参（2026-12-25，feature/congestion-field）

`--congestion alpha`（alpha 为 0.25 的倍数）开启 opt-in 拥堵定价：
每个活的地面移动单位在密度场上盖 5x5 核（切比雪夫距 0/1/2 权重 4/2/1），
进入一格的边代价 += alpha * min(密度, 16) / 4。快照每 tick 在 actor pass
开头重建一次，只定价路线，不改准入。默认关闭，关闭时三组基线
final_hash 与上文逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、Death march `2f0564cb3d487924`）。

flat120 crossing（200 MTNK，3600 tick）：

| alpha | 到达 | 死亡 | 峰值/最终卡死 | 请求/延后 | 展开步 | 帧均 ms |
|---|---|---|---|---|---|---|
| 关 | 84 | 4 | 112/112 | 8,874/809 | 5,018,525 | 0.36 |
| 0.25 | 71 | 6 | 123/123 | 5,096/961 | 5,939,687 | 0.35 |
| 0.5 | 62 | 8 | 135/130 | 3,653/1,100 | 6,688,094 | 0.39 |
| 1 | 58 | 15 | 142/127 | 3,078/1,200 | 7,202,904 | 0.34 |

Potomac 窄桥 crossing（100 MTNK，3600 tick）：

| alpha | 到达 | 死亡 | 峰值/最终卡死 | 请求/延后 | 展开步 | 帧均 ms |
|---|---|---|---|---|---|---|
| 关 | 20 | 6 | 75/74 | 26,124/2,472 | 32,777,208 | 1.16 |
| 0.25 | 22 | 10 | 68/68 | 22,262/263 | 15,838,833 | 0.95 |
| 0.5 | 60 | 11 | 68/24 | 14,861/1,765 | 22,400,073 | 1.00 |
| 1 | 31 | 16 | 67/48 | 20,018/281 | 13,134,961 | 0.81 |

Death.mmx march（2 家 2000 坦克，3600 tick，`--return-at 1800`）：
alpha 0.5 时请求 388,074→374,236、延后 280,617→261,964，
但展开步 1.65 亿→1.88 亿，帧均 2.98→3.17ms。

结论：alpha=0.5 在窄桥上是质变（到达 20→60、最终卡死 74→24），
与设计文档的首选一致；但开阔平地对穿反而单调变差（84→62），
密度定价让单位绕开自家纵队、把对穿面摊得更宽，顶牛更多。
平地死锁要靠 M4 的方向承诺/让行秩序，不是定价能治的；
后续若默认开启，需先解决平地退化（例如只对瓶颈区域定价）。

## M4b 平地让行秩序（2026-12-25，feature/m4b-flat-yield）

`--yield beta`（beta 为 0.25 的倍数，0 = 只有靠右）开启 opt-in
让行定价，与 M3 拥堵场共用每 tick 快照、互不依赖。两部分都只
定价路线、不改准入，只作用于车辆的长途搜索（行程 > 16 格）：

- **靠右车道势**：以过目的地、沿行程方向的直线为中线，右侧
  4 格内最便宜，左侧每步最多多付 1/2。锚在目的地而不是出发点，
  车道在重规划之间保持绝对位置，不会越漂越右。两支对向纵队读
  同一条地理中线、右手边互为左右，相遇前先分道。
- **对向流定价**：每个有目的地的地面单位按八方向航向往流场盖
  5x5 核（权重同拥堵场）；逆着本地流向迈步多付
  `beta * min(逆流强度, 16) / 8`，顺流不付。密度定价分不清敌我
  纵队、对向流定价只躲对向——这是它与 M3 在平地上结论相反的
  原因。

flat120 crossing（200 MTNK，3600 tick）：

| 模式 | 到达 | 死亡 | 峰值/最终卡死 | 请求/延后 | 展开步 | 帧均 ms |
|---|---|---|---|---|---|---|
| 关 | 84 | 4 | 112/112 | 8,874/809 | 5,018,525 | 0.33 |
| yield 0（只有靠右） | 93 | 6 | 101/101 | 7,917/770 | 5,664,177 | 0.35 |
| **yield 0.5** | **102** | 7 | 91/91 | 8,548/839 | 6,197,610 | 0.42 |
| yield 1 | 88 | 7 | 105/105 | 6,998/828 | 6,123,375 | 0.33 |
| yield 2 | 88 | 7 | 105/105 | 7,900/999 | 6,934,682 | 0.34 |
| congestion 0.5 | 62 | 8 | 135/130 | 3,653/1,100 | 6,688,094 | 0.38 |
| yield 0.5 + congestion 0.5 | 67 | 14 | 130/119 | 5,035/1,459 | 8,511,808 | 0.43 |

零售桥（100 MTNK，3600 tick）：

| 场景 | 关 | yield 0.5 | yield 0.5 + congestion 0.5 |
|---|---|---|---|
| Potomac 窄桥到达/最终卡死 | 20/74 | 19/70 | 25/57（congestion 单开为 60/24） |
| BayOPigs 宽桥到达/最终卡死 | 95/2 | **100/0（1624 tick 全到）** | 未测 |

默认关闭时四组基线 final_hash 逐字一致（flat120
`cd280674714a981d`、Potomac `3f9a6226fb213b17`、BayOPigs
`e9dac7df8fbd5f9f`、Death march `2f0564cb3d487924`）。

Death.mmx march（2 家 2000 坦克，3600 tick，`--return-at 1800`）
yield 0.5：请求 388,074→333,467、延后 280,617→226,510、
展开步 1.65 亿→0.50 亿、帧均 2.52→2.30ms。让行定价在
大规模行军上主要省的是重寻路洪泛。

结论与未解问题：

- 靠右+对向流把平地到达 84→102、卡死 112→91，宽桥直接全通，
  但离“平地基本通畅”还远。ASCII 位置图（`--crossing-dump`）
  显示分道几何上成立（带变薄、错开），残余冻结是接口处少数
  单位 interlock 后整条纵队排队等候——定价抽不出已锁死的单位。
- 试过且更差、已回退的：车道偏移 8 格（96）、靠右梯度 x4
  （97/91）、流场向前投影 6 格（80–89）、对向时取消 far_queue
  排队廉价定价（91）、移动层卡死让步（低优先级横移一步再恢复
  目的地，75/81——让步搅动比冻结更伤）。
- 搜索预算是独立因子：展开上限 x4（实验，未保留）让关模式
  84→101、延后 809→3，但与 yield 叠加不增益（93）。预算与
  定价谁先谁后，留待与 M4 一起定。
- yield 与 congestion 在平地和窄桥上都互相拖累（组合劣于各自
  单开的最优），不要默认同开；将来默认开启前需先解决模式
  冲突与兼容身份（同 M3，状态 `serde(skip)`，存档/读档后
  自动关闭）。

## M4 瓶颈方向调度（2026-12-25，feature/m4-bridge-lock）

`--bridge-lock`（`--bridge-lock-tmax N` 调批次长度，默认 1200 tick）
开启 opt-in 桥方向锁：每座桥（bridge_walkable 连通簇）一个方向锁，
状态是模拟状态、进存档进哈希（与 M3/M4b 的定价快照不同，读档后
锁不消失），默认关闭时四组基线 final_hash 逐字一致。

机制：

- 方向由桥上占用者与入口 10 格内接近者共同仲裁：空段时最近的
  接近单位（平局按稳定 id）认领方向，认领发生在任一纵队上桥
  之前，避免两队同 tick 从两端进入后在桥内锁死。
- 反向进桥在准入分类里报 code 2（友军队列类）：搜索按队列定价，
  移动在入口排队。搜索与移动共用同一分类，移动准入
  （track_can_enter）也必须带锁——只带搜索时纵队会沿旧路线
  直接进桥，实测到达只有 30。
- 等待单位的 code2 重寻路 urgency 压到 1，不升级到 urgency 2：
  否则 x1000 定价把等待者绕去远处另一座桥。
- 换向：段清空且反向有等待者自然换向；同向持续放行超过
  t_max 且反向等待 >= 5，或反向最长等待超过 900 tick，停止
  放行新单位、排水后换向；排水 450 tick 清不掉（出口被等待
  纵队堵住）则中止排水、重开同向，防止整段冻结。holder 数
  每 tick 按实际占用重算，死亡/改道/被推离桥不漏计数。

Potomac 窄桥 2x2（100 MTNK，3600 tick）：

| | 拥堵场关 | 拥堵场 alpha=0.5 |
|---|---|---|
| **M4 关** | 到达 20，死亡 6，最终卡死 74 | 到达 60，死亡 11，最终卡死 24 |
| **M4 开** | 到达 62，死亡 14，最终卡死 24，换向 3 | 到达 68，死亡 11，最终卡死 21，换向 3 |

目标（单开 >=80、组合 >=90）未达成，如实记录。锁单开已打过
拥堵场单开（62 vs 60），请求 26,124→10,158、展开步
3,277 万→1,282 万；残余损失主要是战斗：等待纵队停在入口
射程内与过桥纵队交火（死亡 14 vs 基线 6），以及出口被等待
纵队堵住时排水清不掉。试过且更差、已回退：入口前 7 格/4 格
蓄车区（46/55，组合 46/65）、t_max=300 的短批次（25，排水
被出口堵死整段冻结）、W_MAX=1800（53）。

t_max 扫参（锁单开 / +拥堵场，到达数）：300→25/60，
600→54/45，900→63/66，1200→62/67（排水中止版组合 68），
不强制换向→65/67。批次越长越好，说明这座桥的吞吐瓶颈是
换向本身的排水与交火，不是公平性；持续流量场景仍需 t_max
兜底，故默认取 1200 而不是关掉强制换向。

不劣化检查：

- BayOPigs 宽桥锁开：到达 95/100（与关相同），1698 tick
  全部到达或阵亡，最终卡死 0（关时 2），死亡 5（关时 3）。
- flat120 锁开：与关时逐项相同（到达 84、卡死 112、请求/
  展开步相同），平地无桥段、锁不误伤；final_hash 不同仅因
  锁状态本身进哈希。
- Death march 锁开：请求/延后/展开步与关时逐项相同
  （left_out 280,617），该图无桥段被认领（换向 0）。

遗留：等待纵队在入口射程内交火是主要残余损失，下一步候选是
等待位置后撤到射程外（蓄车区 v2，需解决搜索把等待者横向
摊开的问题）或等待时压制自动开火；兼容身份（联机同步）同
M3/M4b，默认开启前再议。

## M4.1 等待后撤 + 压制开火（2026-12-25，feature/m4-wait-setback）

`--bridge-lock-holdfire` 与 `--bridge-lock-setback N`（均蕴含
`--bridge-lock`，默认关）治 M4 残余交火。结论先行：**死亡可压到
0，但到达没有净增益**——交火原本在替方向锁清堵，停火后出口
被等待队列堵死、排水清不掉、换向基本只发生 1 次。目标
（死亡个位数、到达向 80）只达成前半。

机制与语义边界：

- 压制开火是桥区停火：行程跨桥的单位在桥段轴向 ±14、横向
  ±8 的区内不被动索敌、每 tick 清掉已持目标、且目标指派
  本身被门控（`assign_target_represented`）。三层缺一不可，
  实测单独压被动索敌或单独清目标都零效果：受击反击会把
  mission 切成 Attack 并在同一 tick 内在桥边重新指派攻击者。
  因此停火覆盖区内一切 mission，包括显式攻击命令——这是
  opt-in 模式的明示语义，区外完全是上游行为。
- 等待后撤是准入矩形：反向（或排水期）单位不得进入入口侧
  深 N 格、横向桥宽 ±4 的矩形（code 2 队列类），已在矩形内
  的单位可继续移动、不冻结。横向只限桥宽的版本更差，队列
  从矩形两侧摊开重新堵住出口。
- 状态进存档进哈希（仿 M4 锁状态），默认关四组 final_hash
  逐字一致。

Potomac（100 MTNK，3600 tick，到达/死亡/最终卡死）：

| 模式 | 到达 | 死亡 | 最终卡死 | 换向 |
|---|---|---|---|---|
| lock | 62 | 14 | 24 | 3 |
| lock+congestion 0.5 | 68 | 11 | 21 | 3 |
| lock+holdfire | 44 | 0 | 56 | 1 |
| lock+setback4 | 53 | 12 | 35 | 1 |
| lock+setback4+congestion | 65 | 14 | 21 | 4 |
| lock+holdfire+setback4 | 54 | 0 | 45 | 3 |
| lock+holdfire+setback4+congestion | 63 | 0 | 37 | 1 |
| 上行 + yield 0.5 | 68 | 0 | 32 | 2 |
| 上行 yield 0.75 | 72 | 0 | 28 | 1 |

setback 扫参（holdfire+congestion）：3→58、4→63、5→62、
6→57、7→52、8→54，全部死亡 0。数字对参数混沌敏感
（yield 0.75→72、1.0→37），单种子最优不可信，不据此定
默认参数。真实瓶颈已确认是出口互锁：等待队列停在出口
走廊、过桥纵队出不去、排水 450 tick 中止重开同向、
反向饿死；交火杀死队首反而在清堵。下一步应治出口互锁
本身（等待队列横向让出走廊的主动位移、或排水期等待者
后撤指令），而不是继续调停火/后撤参数。

不劣化检查：

- BayOPigs lock+holdfire+setback4：到达 98/100、死亡 0、
  最终卡死 2（lock 单开 95/5/0，关 95/3/2）。
- flat120 lock+holdfire+setback4：与关逐项相同
  （84/4/112，请求/展开相同），无桥段不误伤。
- 默认关四组 hash 逐字一致：Potomac `3f9a6226fb213b17`、
  BayOPigs `e9dac7df8fbd5f9f`、flat120 `cd280674714a981d`、
  Death `2f0564cb3d487924`。

## M4.2 出口互锁治理（2026-12-25，feature/m4-exit-clear）

`--bridge-lock-clear N`（蕴含 `--bridge-lock`，默认关）治 M4.1 暴露的
出口互锁。结论先行：**目标未达成**——基底
lock+holdfire+setback4 到达 54/0 死/卡死 45，clear 6 到达
**61/0/39、换向 3**，离 >=80 还远；但死亡保持 0、反向不再饿死
（换向 1→3 的配置才有这个数字，见下混沌说明）。

先摸清的几何/停位（Potomac 桥段 81,47..86,50，两端 76,48↔91,48）：
等待队列出生点就在出口走廊内（东端出生 x87..96，队首停 x87..90、
y47..50 正堵出口）；桥面 holder 可堆到 15–17（桥面共 24 格）；
排水清不掉时 M4 的 450 tick 中止会重开同向并重置两个时钟，
批次继续放行、桥面继续堆、反向饿死（多数配置换向停在 1）。

机制（两件，都只在 clear 开时生效）：

- 出口走廊流定价：把锁定方向的流盖进出口侧 N 格、横向桥宽 ±4
  的走廊（beta 2），等待列逆流前进的搜索步被定价、横移到走廊
  两侧或后退免费，队列自己排到出口两侧；跨桥行程同时启用
  keep-right 车道势（只对跨段行程，不开全图 yield）。定价只作用
  于搜索，不改准入；clear 字段进锁状态存档/哈希，流场快照本身
  仿 M3/M4b 不进存档。
- 排水超时保留老化：clear 开时排水 200 tick 清不掉不再重置
  时钟重开批次，而是保留等待老化、下一 tick 立刻重新进入排水，
  闸门实际保持关闭到桥面清空、换向发生为止。

试过且更差、已回退：走廊准入冻结（区内只许后退/横出，
clear 4–10 到达 6–37——队首出生在走廊内，冻结等于把他钉在
出口）；主动驱逐到横移槽位+原命令排队恢复（到达 6–32，
槽位被占或穿不过队列本身，nav_queue 恢复也不可靠）；
等待 urgency 压制范围扩大到队尾（数字逐项不变）；
流定价 beta 1 / 4（clear8 到达 40 / 34，beta 2 的 63 是旧
全图 yield 版数字，现行跨段版 clear6=61）；排水超时强制
翻向（换向计数虚高、到达不升）。

Potomac（100 MTNK，3600 tick，到达/死亡/最终卡死/换向）：

| 模式 | 到达 | 死亡 | 卡死 | 换向 |
|---|---|---|---|---|
| 关 | 20 | 6 | 74 | - |
| lock | 62 | 14 | 24 | 3 |
| lock+clear6 | 59 | 15 | 26 | 7 |
| lock+holdfire+setback4 | 54 | 0 | 45 | 3 |
| 上行+clear3/4/5 | 36/35/37 | 0 | 61/65/63 | 1 |
| 上行+clear6 | **61** | 0 | 39 | 3 |
| 上行+clear7/8 | 33/42 | 0 | 63/57 | 1 |
| 上行+clear6+congestion 0.5 | 46 | 0 | 53 | 1 |

参数混沌敏感依旧：clear 深度 5→37、6→61、7→33 不是平滑曲线，
单配置最优不可信；第二种子（0x5EED0002）clear6 数字逐项相同
（61/0/39/3），说明 crossing 出生/命令与种子基本无关，换种子
不能当独立复测。真实瓶颈仍是桥面吞吐本身：出口走廊定价和
排水老化只能让换向发生，3600 tick 内两列各 50 辆过 6 格长
窄桥的物理吞吐不够，>=80 需要更早的批次计量或目的地侧
疏散（到达车辆停在对岸中心堵出口），不在本轮范围。

不劣化检查：

- BayOPigs base+clear6：到达 96/100、死亡 0、卡死 4（关 95/3/2，
  M4.1 组合 98/0/2）。
- flat120 base+clear8：与关逐项相同（84/4/112，请求/展开相同），
  无桥段不误伤；hash 不同仅因锁状态进哈希。
- 默认关四组 hash 逐字一致：Potomac `3f9a6226fb213b17`、
  BayOPigs `e9dac7df8fbd5f9f`、flat120 `cd280674714a981d`、
  Death `2f0564cb3d487924`。

## M4.3 批次计量 + 目的地疏散（2026-12-25，feature/m4-metering）

`--bridge-lock-meter N` 与 `--bridge-lock-disperse`（均蕴含
`--bridge-lock`，默认关）。结论先行：**两件都更差，目标未达成**。
基底 lock+holdfire+setback4+clear6 的 61/0 死/卡死 39/换向 3，
计量与疏散任何组合都没有超过它；代码保留为 opt-in 实验开关，
默认关零影响，结论是不要默认开启。

机制：

- 批次计量：同向在桥段内单位数达到 N 后，后续同向进入在
  移动准入被拒（code 2），入口外等待；计量等待者全队列压制
  urgency 升级。只执法移动步、不进搜索定价——第一版进搜索
  定价时入口 code2 让搜索绕去远桥（meter 4..12 到达 3..35，
  未保留该执法方式，数字见下曲线注）。状态进存档进哈希。
- 目的地疏散：终局位置图（`--crossing-dump` 已修正为到达
  单位的最终停位，此前是到达时刻位置）确认到达车辆停在对岸
  中心附近、与等待队列混在出口区。疏散给停在锁定段出口走廊
  （出口外 10 格、横向桥宽内）且空闲（无导航目的地）的单位
  一个斜向目的地：轴向再过出口 8 格、横向到桥宽外 6 格。
  只动空闲单位，不覆盖显式命令。试过纯横移（50/0/50）、
  横向桥宽 ±2 的斜移（45/2/53），现行窄走廊斜移最好但仍
  低于基底。

Potomac（100 MTNK，3600 tick，到达/死亡/最终卡死/换向）：

| 模式 | 到达 | 死亡 | 卡死 | 换向 |
|---|---|---|---|---|
| 基底 lock+holdfire+setback4+clear6 | 61 | 0 | 39 | 3 |
| 基底+meter4/6/8/10 | 10/3/6/9 | 0 | 68/64/66/65 | 1 |
| 基底+meter12/14/16 | 46/38/41 | 0 | 54/62/59 | 1 |
| 基底+meter20 | 61 | 0 | 39 | 3 |
| 基底+disperse | 55 | 0 | 45 | 1 |
| 基底+disperse+meter12 | 28 | 0 | 42 | 1 |
| lock+meter6/8 | 22/31 | 26/34 | 47/30 | 1 |
| lock+disperse | 58 | 16 | 23 | 2 |

计量曲线不是混沌单点：N 越小越差、N=20 回到基底逐项相同
（holder 峰值 15-17，20 基本不触发）。机制解释：桥面堆满的
压力本身是出口队列 shuffle 的推进力，计量卸掉压力后桥面
批次停在出口互锁里、排水反复中止、换向停在 1。疏散同理
扰动了基底的脆弱 shuffle 平衡，换向 3→1。

物理吞吐账（修正 M4.2 的判断）：2 辆 MTNK 对穿同几何
completed_tick=120（中心距 15 格、到达半径 6，含下令摊开），
即约 8-13 tick/格。桥面 6 长 x 4 宽、四车道连续单向放行
的理论流量约 4 辆/13 tick，3600 tick 量级上千辆；即使单
车道也有约 277 辆。排水一趟约 6 格 x 13 = 78 tick 加出口
清空。**所以 80 不是桥面物理上限**，残余瓶颈是出口/入口
队列 shuffle 与批次时序，计量和疏散都治错了方向：它们减少
或扰动了推进 shuffle 的压力。下一步若继续，应治等待队列
本身的排队秩序（入口侧分道蓄车、出口侧单向车道承诺），
而不是限制上桥或搬走到达车辆。

不劣化检查：

- BayOPigs 基底+meter12+disperse：到达 97/100、死亡 0、
  卡死 3（关 95/3/2，M4.2 组合 96/0/4）。
- flat120 基底+meter12+disperse：与关逐项相同
  （84/4/112，请求/展开相同），无桥段不误伤。
- 默认关四组 hash 逐字一致：Potomac `3f9a6226fb213b17`、
  BayOPigs `e9dac7df8fbd5f9f`、flat120 `cd280674714a981d`、
  Death `2f0564cb3d487924`。

## M4c 平地接口方向承诺（2026-12-25，feature/m4c-interface-lock）

flat120 接口形态（`--crossing-dump`）：两支纵队是两条斜带，在中部
宽正面相撞互锁，到达者已在两端、卡死带横贯中部。试了四条路，
只有批次保持（batch hold）有效：

- **非对称定价**（`--interface-lock-period N`）：每个行进轴一个方向
  有优先权、另一方向付强对向流价（beta 2 等效），周期翻转防饿死。
  单开最好 period 300 到达 97/200；叠 yield 0.5 反降到 94。
- **准入闸门**（`--interface-lock-gate N`）：让行方向在强对向流格前
  code 2 排队。阈值 4..24 到达 84..93，队列墙堵住优先方向。
- **车道准入承诺**（`--interface-lock-lane N`）：keep-right 从定价
  升级为准入（长途不得进入目的地线右侧 N 格以内，除非改善横向
  偏移）。灾难性更差：lane 0..6 到达 18..79，code 2 全图触发
  重寻路洪泛（请求 3.6 万..4.4 万、展开 4100 万..5100 万步）。
- **搜索预算**（`--interface-lock-budget N`）：batched 搜索展开上限
  倍率。单独 x4 到达 101（延后 809→3），与 yield/方向定价叠加
  都不增益（93/90）。
- **批次保持**（`--interface-lock-hold`，周期默认 900）：相位内
  让行方向不得迈出前进的一步（只执法移动步、搜索照常路由，
  仿 M4.3 计量），整列原地等待、优先方向穿过开阔地，相位翻转
  释放。单开 102..104；叠 yield 0.5 是质变：

flat120 crossing（200 MTNK，3600 tick，到达/死亡/最终卡死）：

| 模式 | 到达 | 死亡 | 最终卡死 | 请求/延后 |
|---|---|---|---|---|
| 关 | 84 | 4 | 112 | 8,874/809 |
| yield 0.5 | 102 | 7 | 91 | 8,548/839 |
| 方向定价 p300 | 97 | 6 | 97 | 8,979/827 |
| 预算 x4 | 101 | 1 | 97 | 8,533/3 |
| hold p900 | 104 | 12 | 84 | 13,216/2,685 |
| hold p600 + yield 0.5 | 116 | 10 | 74 | 10,111/3,031 |
| **hold p900 + yield 0.5** | **130** | 9 | **61** | 10,394/3,034 |
| hold p1200 + yield 0.5 | 129 | 13 | 58 | 12,126/3,055 |
| hold p900 + yield 0（只有靠右） | 125 | 12 | 63 | 11,687/2,287 |
| hold p900 + yield 0.5 + 预算 x2/x4 | 118/106 | 11/13 | 72/81 | 延后降但到达降 |
| hold 只在接口附近（gate 1..12）+ yield | 86..96 | 5..10 | 96..108 | 接触后保持太晚 |

周期 900..2400 是平台（127..130），相位偏移（初始优先方向翻转）
更差（106..107），拥堵场叠加照例拖累（93）。目标 150 未达成。

**作用域问题（不要默认开启）**：hold 是全图按轴保持，在别的场景
有害——Potomac hold+yield 到达 15（关 20）、BayOPigs 84/死亡 16
（关 95/3）、Death march 请求 388,074→709,057、延后
280,617→605,824。平地收益来自整列在出发地等待，真实对局里
全图按轴冻结一方向不可接受；下一步应把保持限定在检测到的
接口区域（动态瓶颈段）或只对长途行军命令生效，而不是继续调
周期。状态仿 M3/M4b 走拥堵快照（`serde(skip)`，相位由模拟
tick 派生，读档后重开模式相位一致）；兼容身份同前未做。
默认关四组 final_hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`）。

## M4d 批次保持限定作用域（2026-12-25，feature/m4d-scoped-hold）

M4c 的 hold 是全图按轴保持，flat120 有效（130）但 Potomac 15、
BayOPigs 84/死亡 16、Death 请求 388,074→709,057。本轮给 hold
加三个 opt-in 子开关限定作用域，只执法移动步、不改搜索定价
（无战略绕路风险：搜索路由不变，被保持的只是前进的步子）：

- `--interface-lock-hold-trip N`：只保持剩余行程（曼哈顿格）
  大于 N 的长途行军。被保持者不动、剩余行程整相位高于阈值；
  优先列穿行中剩余行程跌破阈值，翻转不冻结它。桥行程短，
  理应豁免——但 Potomac/BayOPigs 出生偏移与绕行使部分单位
  剩余行程仍 >32，trip 32 时 Potomac 18、BayOPigs 94；
  trip 48 时 BayOPigs 100/死亡 0（与 yield 单开逐项接近），
  Potomac 仍 18（yield 单开 19、关 20，差 1–2 在混沌量级）。
- `--interface-lock-hold-move`：只保持 plain Move 命令。
  实测无效：march 的 attack-move 在移动层 mission 同样是
  Move，Death 照样爆（708,375）。保留为实验开关，结论不用。
- `--interface-lock-hold-density N`：邻域密度（5x5 核盖章值）
  超过 N 的单位豁免。Death 每边 1000 辆挤成一团，整团批次
  保持冻结一半并洪泛 path batch；flat120 每边 100 辆队形
  开阔。密度扫参（trip 32、yield 0.5，flat 到达 / Death 请求）：
  16→97/380,769，20→110/446,827，24→111/467,849，
  25→115/423,882，26→132/451,198，27→118/412,768，
  28→122/499,798，32→121/554,830，48→126/750,563。
  趋势是密度上限越松 flat 越好、Death 越爆，26–28 是拐点带；
  单点数字混沌敏感（25→115、26→132、27→118），不可当最优。
- 试过且回退：保持等待者压制 code2 重寻路梯子——Death 请求
  反升 738,981、flat 降到 115。洪泛不是重寻路梯子贡献的。

定版配置 `--yield 0.5 --interface-lock-hold-trip 48
--interface-lock-hold-density 26`（3600 tick，种子 0x5EED0001）：

| 场景 | 关 | yield 0.5 | 全图 hold+yield | 限定 hold+yield |
|---|---|---|---|---|
| flat120 到达/死亡/卡死 | 84/4/112 | 102/7/91 | 130/9/61 | **133/11/56** |
| Potomac 到达/死亡/卡死 | 20/6/74 | 19/7/70 | 15/5/76 | 18/4/74 |
| BayOPigs 到达/死亡/卡死 | 95/3/2 | 100/0/0 | 84/16/0 | **100/0/0** |
| Death 请求/延后/展开 | 388,074/280,617/1.65亿 | 333,467/226,510/0.50亿 | 709,057/605,824/1.93亿 | 449,192/330,757/0.56亿 |

flat 保住并略超全图版（133 vs 130，混沌量级内）；BayOPigs
完全恢复；Potomac 18 vs 关 20（yield 本身占 1）；Death 请求
回到关的量级（+16%，延后 +18%），展开步仍只有无关的三分之一。
trip 56 同密度 flat 117、Death 441,582，阈值再高 flat 收益掉。
默认关四组 final_hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`）。状态仿 M4c 走拥堵快照
（`serde(skip)`，相位 tick 派生）；兼容身份同前未做，
默认开启前需多地图验证密度拐点带。

## M4e 敌我区分（2026-12-25，feature/m4e-faction）

`--faction` 是统一 opt-in 子开关，跟随各机制：桥段区内出现敌对
（非双向结盟）势力时该段 contested，方向锁/setback/等待 urgency
压制/桥区停火对所有人对称暂停——锁是模拟全局机制，敌方不能认领
方向把我方冻在桥口挨打，停火不能覆盖战斗；faction 模式下停火只
压被动索敌，不清已持目标、不门控目标指派，显式攻击命令永不被覆盖。
定价场按势力分开建：每家只数友军密度/流（不为躲敌军绕路，保进攻
意图），敌军盖半径 6 接触区，被批次保持的单位有敌接触即释放。
新 bench 场景：`--crossing-allied`（两家结盟的友军对穿）、
`--crossing-intercept`（house1 停在出口拦截，house0 过桥）。
联盟判定用上游 `HouseAlliances::is_allied` 双向互认；bench 结盟直接
写 ally bit（CanAlly 是对局外交门槛，被动 bench 势力过不了）。

数字（3600 tick，种子 0x5EED0001，到达/死亡/最终卡死）：

| 场景 | 区分关 | 区分开 |
|---|---|---|
| Potomac 敌军对穿 桥定版 | 61/0/39 | 20/6/74（contested 暂停锁，回到关基线量级） |
| Potomac 友军对穿 桥定版 | 0/0/75 | 0/0/75（数字逐项相同，contested=false） |
| Potomac 出口拦截 桥定版 | 3/0/91 | 11/6/83（停火解除、能还击） |
| flat120 敌军对穿 平地定版 | 133/11/56 | 122/7/71（接触释放保持+只数友军流） |
| flat120 友军对穿 平地定版 | 120/0/80 | 120/0/80（逐项相同） |
| flat120 友军对穿 关 | 108/0/92 | — |
| BayOPigs 平地定版+faction | 100/0/0（M4d） | 99/1/0 |
| Death 平地定版 请求/延后 | 449k/331k（M4d） | 431k/321k |
| Potomac congestion0.5 | 60/11/24 | 34/12/24（敌军密度原本在帮分流） |

结论与遗留：敌我区分的正确性目标达成（敌方认领堵桥、停火不还击、
保持挨打三类失败消除，友军场景数字不变），但暴露两个真问题。
一是友军窄桥对穿到达 0：敌军版 61 靠交火清堵+停火 shuffle，
友军队列廉价定价、无人让出出口，锁/计量/setback/clear/拥堵/yield
全试过都是 0——友军优先级/车队承诺（路线图新想法）才是正解，
本轮不顺手扩围。二是定价只数友军在窄桥显著变差（60→34）：
敌军密度分流去平行桥在对穿场景有效，但与进攻意图冲突，
默认开启前需 Logan 在「不绕敌」与「借敌分流」之间取舍。
默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、Potomac
`3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、Death
`2f0564cb3d487924`）。矿车场景后置。

## M4f 友军优先级 / 车队承诺（2026-12-25，feature/m4f-convoy）

M4e 暴露的真问题：Potomac 友军窄桥对穿到达 0/100，锁/计量/
setback/clear/拥堵/yield 全试都是 0。根源是友军队列格子走
廉价的友军队列类（code 2），搜索直穿队列、无人 shuffle 让出
出口；敌军队列是昂贵类，搜索绕行反而把出口蹭开（敌军版
桥定版 61 靠的就是这个加交火清堵）。

`--convoy`（蕴含 `--bridge-lock --faction
--bridge-lock-disperse`）是车队承诺：方向锁以整列为批次单位，
等待列在出口走廊内的友军单位主动横移让出整个出口面
（出口外 18 格、横向桥宽 ±8，停车点横向 ±11），原目的地
存进锁状态（进存档/哈希），方向翻转/段空闲/contested 时
恢复。三个实测教训：只让走廊口（12 格/±3）不够，等待列
其余单位仍堵出口面（31–36，flips 卡在 1）；被让行单位
必须计入等待老化，否则方向永不翻转；让行目的地要每
150 tick 重发棘轮，一次横移命令在挤满的队列里只 shuffle
原地（持守首令 11，反复重发 35，再叠到达疏散 74——
过桥列停在自己出口里，disperse 清空闲到达者是另一半）。
目的地发布经 path batch 异步，靠 dest 不匹配检测玩家重下令
会把每个 yield 在下一 tick 误杀；车队承诺期间单位归机制
所有，恢复时覆盖期间的命令，这是 opt-in 的明示语义。

`--priority`（蕴含 `--convoy`）是交通优先级：矿车
（`is_harvester` 或 Harvest/Return mission）3 > 攻击类
mission 2 > Move/Patrol 1 > 其他 0。优先级只管方向认领
仲裁（高优先级先认领，平局稳定 id）和等待老化权重
（矿车等待翻转更快），**不豁免让行**——豁免版实测全矿车
对穿 0/100，没人让出口桥面永不排空。慢车让快车（同向
超车横移）本轮后置：模拟里没有现成的车队/编队标识可挂
（formation 只有到达槽位），且窄桥场景的瓶颈是出口面不是
同向速度差。

数字（3600 tick，种子 0x5EED0001，到达/死亡/最终卡死）：

| 场景 | 关/基底 | convoy | convoy+priority |
|---|---|---|---|
| Potomac 友军对穿 MTNK | 0/0/79（桥定版 0/0/75） | **74/0/26** | 74/0/26 |
| Potomac 友军对穿 HARV | — | 90/0/10 | 90/0/10 |
| Potomac 友军对穿 MTNK+HARV | — | 82/0/18 | 82/0/18 |
| Potomac 敌军对穿 桥定版+faction | 20/6/74 | 20/6/74（contested 暂停） | — |
| Potomac 出口拦截 桥定版+faction | 11/6/83 | 11/6/83（逐项相同） | — |
| flat120 友军对穿 平地定版 | 120/0/80 | 120/0/80（逐项相同） | — |
| flat120 敌军对穿 平地定版 | 122/7/71 | — | — |
| BayOPigs 敌军 平地定版 | 99/1/0 | 99/1/0 | — |
| BayOPigs 友军对穿 | — | 99/0/1 | — |
| Death 平地定版 请求/延后 | 431,318/321,224 | 431,318/321,224（逐项相同） | 同左 |

优先级在本组场景中性（同优先级或矿车占比高时认领/老化
权重不改变批次顺序，90/82/74 与 convoy 逐项相同）；
它的作用域是混合优先级车队抢同一瓶颈时的认领顺序，
bench 暂无此场景。Potomac 友军 convoy 请求 25,052→1,650、展开
10,162,742→103,033，flips 2（整列过、翻转、整列过），
yielded 终局 0（全部恢复）。目标 ≥60 达成（74，死亡 0）。
默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`）。兼容身份（联机同步）同前未做；
yielded 状态进存档/哈希。敌我争桥的强过/改道/分兵是战术
决策归指挥官层，寻路层只提供 contested 状态与执行原语，
本轮未做战术决策。

多地图验证（2026-12-26，96 格）：见 [VALIDATION-2026-12-26.md](VALIDATION-2026-12-26.md)。

## M4g 规模门控+参数自适应（2026-12-26，`--adaptive`）

`--adaptive` 蕴含全定版组合（yield 0.5、interface period 900
+hold+trip 48+density 26、bridge-lock+holdfire+setback 4
+clear 6+disperse+convoy+priority；锁的 faction 由 adaptive
打开，定价场 faction 仍需显式 `--faction`——友军限定定价
flat 敌军 133→122，是语义选择不默认），再按模拟状态分级。
分级判定只用地图几何+单位计数，确定性全序不变。

分级变量与公式：

| 变量 | 来源 | 分级 |
|---|---|---|
| 桥段长/宽 | 段 bounds（轴向/横向） | clear：长≥20 全深、长≥7 半深、否则全深；setback：长≥14 或长≥7 压到 2；convoy 出口面深 clamp(长+6,18,30)、半宽 clamp(宽+4,8,12)、停车横移 clamp(宽+7,11,15)；接近区 clamp(长,10,18)、横向 clamp(宽+4,6,12) |
| 平行绕行桥 | 中心 Chebyshev ≤64 内其他段数 bypass | 短桥（长≤5）+bypass≥3 整段停用（Deadman 型，锁/setback/clear/停火/疏散/convoy 全停，如 contested）；bypass≥5 clear=0（Carville 型，clear 任何深度灾难） |
| 出口空间 | 两端出口矩形（深 18、横向 span±8）内可站立格最小值 | <120 时 clear 半深、setback≤2（六图实测 173–299，未触发，公式保留） |
| 军队规模 | 每 tick 存活机动单位数 | hold 份额：≤240 全开、240–320 线性降到 0、320–900 休眠、900–1400 线性恢复、≥1400 全开（400 march 爆炸、200 crossing 与 2000 march 健康的非单调分级） |
| 邻域密度 | 5×5 核密度 vs cap | cap 以下 4 点内 hold 份额线性收缩（(cap+1−密度)/5），cap 以上豁免不变（保密度核心释放） |
| 行程长度 | 搜索 start→goal Manhattan | ≤48 格的短程不做平地 yield 定价（桥面行程归桥锁；全开时 Deadman 友军 66→13），clear 走廊定价仍适用 |
| 单位类型 | 载具/步兵 | convoy 横移只对载具；段上只有步兵流量时整段停用（步兵共享子格、自行 shuffle；Potomac 友军 E1 锁开 14→停用后 21=关）；步兵等待压制与载具同走 hold 压制（walk ladder 原无 cap） |
| 保持期重寻路 | hold 等待判定 | 规模 >240 时保持等待者不注册 re-path（车辆/步兵/并行 pass 三处）；小纵队保留 shuffle（flat 敌军压制后变差） |

复测（3600 tick，种子 0x5EED0001，到达/死亡/最终卡死）：

| 场景 | 关 | 验证定版 | `--adaptive` |
|---|---|---|---|
| Deadman 友军 | 66/0/34 | convoy 49/0/47 | **66/0/34**（=关） |
| Deadman 敌军 | 68/2/30 | 窄桥 27/0/67 | **68/2/30**（=关） |
| Hills 友军 | 4/0/96 | convoy 17/0/69 | **59/0/36** |
| Hills 敌军 | 80/8/12 | 窄桥 71/0/29 | 75/7/18 |
| amazon 友军 | 1/0/64 | convoy 36/0/64 | 39/0/61 |
| amazon 敌军 | 93/3/4 | 窄桥 93/0/7 | 90/5/5 |
| Carville 友军 | 25/0/65 | convoy 45/0/44 | 45/0/44 |
| Carville 敌军 | 37/23/40 | 窄桥 30/0/67 | 37/23/40（=关） |
| BayOPigs 友军 | 3/0/75 | convoy 99/0/1 | 99/0/1 |
| BayOPigs 敌军 | 95/3/2 | 窄桥 96/0/4 | 92/7/1 |
| Potomac 友军 | 0/0/79 | convoy 74/0/26 | 74/0/26 |
| Potomac 敌军 | 20/6/74 | contested 20 | 18/8/68 |
| Potomac 友军 E1 | 21/0/79 | — | 21/0/79（=关） |
| Potomac 友军 HARV | — | convoy 90/0/10 | 90/0/10 |
| flat80/120/160 敌军 | 86/84/79 | 定版 127/133/129 | **131/135/142** |
| flat80/120/160 友军 | 111/108/111 | 定版 120 | 121/121/121 |

march 请求/展开（关→验证定版→adaptive）：Death 400
7,896/0.56M → 45,380/4.03M → **10,302/1.10M**（+30%）；
Bermuda 400 3,035/5.98M → 7,776/24.3M → **3,262/7.33M**
（+7.5%）；Death 2000 388,074/165M → 449,192/56M →
**308,171/51.6M**（请求低于关）。

悬崖曲线：density 25/26/27 flat120 adaptive
116/135/130（验证硬帽 106/133/116）；clear 5/6/7
Potomac 友军 adaptive 74/74/74（验证敌军窄桥
37/61/33；adaptive 敌军 contested 停用 clear，
三档逐项相同 18/8/68）。

默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`）。`cargo check -p
vera20k-sim-pathfinding -p vera20k-core --all-targets` 通过；
pathfinding 测试 133 passed / 2 ignored（doctest 因 SSH
会话 rustdoc 软链 WinError 448 未跑，同前）。

遗留：amazon 友军 39 仍低（出口面分级未治，整列卡在
出口侧）；敌军桥 adaptive≈关是 contested 语义（停火换
到达的取舍归 Logan）；兼容身份、停火/车队所有权语义
仍未做，默认开启前置 (d) 不变。分级阈值（240/320/900/
1400、bypass 3/5、行程 48）由六图+三 flat+march 三档
标定，换图仍可能漂移，默认开启前需再跑完整矩阵。

## 上游同步（2026-12-26，chore/upstream-sync-2026-12-26）

merge upstream/main（同步点 `ecf6c1dad2`，fork 基线
`c403ebd` 以来 42 个上游提交）进 fork，merge 提交
`ead7da3a90`。唯一冲突 `src/bin/sim-bench.rs` 一处：
computers 判定两边 arm 都保留（上游 Skirmish+
load_checkpoint、我方 March|Crossing）；Args 自动合并，
上游新参数（`--ai-report-dir`/`--save-checkpoint`/
`--verify-replay-seeks` 等）与 crossing/全部 opt-in
开关共存，usage 冒烟确认。寻路核心/object_entry/
path_batch/cheats 上游未触碰。

复测（3600 tick，种子 0x5EED0001）：默认关四组与同步前
逐项相同，final_hash 未变（上游 world_hash 重构未影响
这四组口径）——flat120 84/4/112 `cd280674714a981d`、
Potomac 20/6/74 `3f9a6226fb213b17`、BayOPigs 95/3/2
`e9dac7df8fbd5f9f`、Death 请求 388074/延后 280617
`2f0564cb3d487924`。定版抽查不变：flat120 `--adaptive`
135/11/54，Potomac 友军 `--convoy` 74/0/26（请求
1650）。`cargo build --profile fast --bin sim-bench`、
`cargo check -p vera20k-sim-pathfinding -p vera20k-core
--all-targets` 通过，pathfinding 测试 133 passed /
2 ignored（doctest 因 SSH rustdoc 软链 WinError 448
未跑，同前）。

## M4h amazon drain + Hills flips（2026-12-26，feature/m4h-drain）

矩阵标红/弱格治理。全部 opt-in 跟随 `--adaptive`/`--convoy`，
默认关零影响（四组 hash 逐字一致，见下）。

根源复核（隔离实验，3600 tick 种子 0x5EED0001）：
- amazon 友军 drain 冻结：M4.2 排水超时 200 tick 后 abort
  并重置 `drain_since`、保留老化下 tick 重触发，累计排水
  年龄从不记录；到达列停东出口走廊、尾部 4 辆卡桥东段，
  drain 永不完成、方向永不翻转、yielded 54 永不恢复。
  convoy 单开即复现（36/0/64），与 adaptive 无关。
- Hills 敌军请求 3088→8714（flips 68）：yield 单开请求
  2996、桥锁+faction 单开 =关 3088 但 flips 75（contested
  时门控暂停、refresh 仍仲裁翻转）；桥组合 5309，单件
  convoy+priority 6331（让行不查敌友，非 contested 窗口
  把敌军等待者横移再恢复）、disperse 3681（无等待者也
  疏散）、setback 3459。目的地落在桥段 span 内的单位被
  `travel_sign` 拒绝计数，桥面读空、反复重仲裁。
- Hills 友军 flips 402：空段 direction 重置 0、每 platoon
  间隙重新仲裁 claim，每次清场都计一次 flip。

修复（`core.rs`/`actor_pass.rs`，状态进存档/哈希仿 M4，
诊断计数 seg_flips/contested_ticks 只进 summary）：
1. drain 累计年龄 `drain_age_since`（跨 abort/re-fire
   保留），convoy 下累计超 250+桥长×25 tick 且对方有
   等待者则强制翻转、恢复 yielded 列（尾部已在桥面不
   受门控）。
2. contested 且 adaptive 时冻结仲裁（direction=0、
   draining 清），不再在悬置背后翻转。
3. convoy 让行友军限定：候选须与所有桥上/同向行进单位
   双向结盟才横移。
4. disperse 等待者门控：adaptive 时对方 waiters=0 不疏散。
5. 桥面 dest-in-span 单位按实际行进方向计 holders
   （toward_sign 兜底，仅桥面计数，不计 waiters/不门控）。
6. adaptive 方向保持：双向在桥/空段闲置不重置 direction；
   长桥（长≥14）空段迟滞，距同侧 last_presence <
   clamp(长×12,180,360) 不交方向。

复测（3600 tick，种子 0x5EED0001，`--adaptive`）：
| 场景 | 前 | 后 |
|---|---|---|
| amazon 友军 | 39/0/61（house1 0/50） | 50/0/50（house1 11/50，flips 8） |
| Hills 敌军请求 | 8714（+182% 标红） | 3637（+18%，到达 77/8/15，flips 12） |
| Hills 敌军 +faction 请求 | 5084（+65% 标红） | 3637（+18%） |
| Hills 友军 | 63/0/31 flips 402 请求 18442 | 61/0/33 flips 313 请求 14211 |
| Carville 友军 | 45 | 43/0/47 flips 7 |
| Potomac 友军 | 74/0/26 | 74/0/26 flips 2 |
| Deadman 友/敌 | 66/68 | 66/0/34、68/2/30 flips 0 |
| BayOPigs 友军 | 99 | 99/0/1 |
| flat120 敌军 | 135 | 135/11/54 |

标红：adaptive 1 格（Hills 敌军）与 faction 的 Hills 格
消除；Death march400 `--adaptive --faction` 请求 14938
不变（+89% 标红仍在，本轮未治，faction 定价路径）。
未达目标：amazon 50<60（批次仍被出口走廊到达列截断，
house1 仅 11 过）；Hills 友军 flips 313 远非个位数
（方向保持+迟滞只降 402→313，到达 63→61）；Carville
友军 43<45。

已否（实测回退）：dest-in-span 全计数+门控（Hills 友军
flips 1077、到达 52）；全段迟滞（flips 74 但到达 51）；
到达单位强制疏散出出口走廊（amazon 50→39、Hills 友军
61→40、Carville 43→17，M4.3 疏散扰动教训重演）；
drain 限 450+长×25 与 250+长×25 到达同为 50。

默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`）。`cargo check -p
vera20k-sim-pathfinding -p vera20k-core --all-targets` 通过；
pathfinding 测试 133 passed / 2 ignored（doctest 因 SSH
会话 rustdoc 软链 WinError 448 未跑，同前）；rustfmt 只跑
改动两文件，格式化后抽查 hash 不变。

## M4i amazon/Hills 友军继续治理（2026-12-26，feature/m4i-amazon-hills）

全部 opt-in 跟随 `--adaptive`，默认关零影响（四组 hash
逐字一致，见下）。

形态复核（dump，3600 tick 种子 0x5EED0001）：amazon 友军
50/0/50 终局 dir=1、holders=[0,4]、waiters=[42,0]、
yielded=42——东行批次尾部卡桥东段、到达列停东出口走廊，
西行列整列 yielded 等待；2200 tick 后到达冻结。批次周期
由固定 t_max=1200/W_MAX=900 决定，与桥长无关：一个批次
把远端出口填满后，尾部与对方整列陪等整个周期。Hills
友军 flips 313 分布：主桥（76,73..97,76，长 22）131、
东小桥（106,77..109,80，长 4）141、西小桥
（63,67..66,71，长 5）41——小桥 bypass=2 未达 M4g
停用门槛（长≤5 且 bypass≥3），目的地/集结区附近的
shuffle 流量让其反复重仲裁。

修复（`core.rs`，无新状态字段）：
1. 分级老化 `ageing_for`：adaptive 且 bypass 2..=4 时
   t_max=min(t_max, clamp(桥长×50,300,1200))、
   W_MAX=clamp(桥长×25,200,900)。短批次在出口填满前
   交替。bypass 限定是实测：无限定版 Potomac 友军
   74→71（bypass 0 孤桥无第二路线吸收交替）、Carville
   友军 43→39（bypass 8 应分流而非交替），限定后两格
   恢复 74/43。
2. 小桥停用门槛 bypass≥3 降到 ≥2（长≤5 不变）：
   Hills 两座小桥整段停用，flips 182 归零。
3. 长桥（长≥14）空段迟滞宽限 clamp(长×12,180,360)
   扩到 clamp(长×30,300,750)；×40/900 与 ×30 逐项
   相同，保留 ×30。

复测（3600 tick，种子 0x5EED0001，`--adaptive`）：
| 场景 | 前 | 后 |
|---|---|---|
| amazon 友军 | 50/0/50（house1 11/50，flips 8） | **90/0/10**（house1 44/50，flips 38，请求 9398→6069） |
| Hills 友军 | 61/0/33 flips 313 请求 14211 | **63/0/37 flips 10** 请求 15381 |
| Hills 敌军 | 77/8/15 请求 3637 | 80/7/13 请求 3792（关 3088，+23%） |
| Carville 友军 | 43/0/47 flips 7 | 43/0/47 flips 7 |
| Potomac 友军 | 74/0/26 flips 2 | 74/0/26 flips 2 |
| BayOPigs 友军 | 99/0/1 | 99/0/1 |
| Deadman 友/敌 | 66/0/34、68/2/30 | 66/0/34、68/2/30 |
| amazon 敌军 | 90/5/5 | 90/5/5 |
| flat120 敌军 | 135/11/54 | 135/11/54 |

amazon 目标 ≥60 达成（90）；Hills 友军 flips 313→10
（个位数目标差 1，剩余为主桥真实批次交替）、到达
61→63。Hills 敌军请求 3637→3792、到达 77→80，
仍在标红线内（关 +23%）。Death march400
`--adaptive --faction` +89% 标红本轮未治，如实记。

默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`，Death 请求 388074/延后
280617 逐项相同）。

## M4j Death400 faction 标红治理（2026-12-26，feature/m4j-faction-scale）

矩阵最后一格标红：Death march400 `--adaptive --faction`
请求 14,938（关 7,896，+89%，红线 +50%；adaptive
10,302）。全部 opt-in，默认关零影响（四组 hash 逐字
一致，见下）。

隔离实验定位（3600 tick，种子 0x5EED0001，Death400
请求）：yield 0.5 单开 6,849、+faction 6,950（定价只数
友军流本身无害）；faction 单开 =关 7,896；adaptive+
faction 把 yield 压到 0.25/0 仍 14,354/13,760；桥
clear/setback 置 0 逐项不变（Death 无桥 flips=0）；
hold 失效（hold-trip 999 或 hold-density 1）后请求
6,970——元凶是 interface hold 与 faction 的相互作用。
机制：hold 规模门控在 321–900 休眠，但 400 档交战
减员后存活机动单位落回 241–320 爬坡带，hold 部分
重新生效；per-house 定价场 density 只数友军（约全局
密度一半），density cap 26 按全局密度标定，豁免几乎
不触发，被 hold 的纵队对着 hold 重寻路（接触释放的
单位自由移动/重寻路加剧 churn）。手改 cap 13 实测
请求 10,987；cap 18/20 为 12,690/13,299。全局 cap 13
则伤 flat120 faction 到达 106→91（200 单位小纵队
豁免过宽），故按规模分级而非全局改 cap。

修复（`core.rs::density_exempts`，无新状态字段）：
faction+adaptive 且存活机动单位 241–900 时 density
cap 减半，恢复豁免份额；≤240 小纵队与 >900 大军
保持标定 cap。语义不变：定价仍只数友军（决策 3 保
进攻意图），只是豁免阈值按友军密度口径折算。

复测（3600 tick，种子 0x5EED0001）：
| 场景 | 前 | 后 |
|---|---|---|
| Death400 adaptive+faction 请求 | 14,938（+89% 标红） | **10,987（+39%）**，展开 1.39M→1.09M |
| Death400 adaptive 请求 | 10,302 | 10,302（逐项不变） |
| Bermuda400 adaptive+faction 请求 | 3,299 | 3,299（hash 逐项不变） |
| flat120 敌军 adaptive+faction | 106/6/88 | 106/6/88（逐项不变） |
| flat120 敌军 adaptive | 135/11/54 | 135/11/54 |
| amazon 友军 adaptive | 90/0/10 flips 38 | 90/0/10 flips 38 |
| Hills 友军 adaptive | 63/0/37 flips 10 | 63/0/37 flips 10 |
| Hills 敌军 adaptive 请求 | 3,792（到达 80/7/13） | 3,792（80/7/13） |
| Potomac 友军 adaptive | 74/0/26 | 74/0/26 |
| BayOPigs 友军 adaptive | 99/0/1 | 99/0/1 |
| Deadman 友/敌 adaptive | 66/0/34、68/2/30 | 66/0/34、68/2/30 |

标红消除：Death400 faction +89%→+39%，进红线内且
接近 adaptive 的 10,302。矩阵 adaptive/faction 两
配置标红格至此清零（Hills 敌军 M4h/M4i 已治）；
默认开启仍被兼容身份与语义决策（车队所有权等）
挡住，不在本轮范围。

默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、
Death `2f0564cb3d487924`，Death 请求 388074/延后
280617 逐项相同）。`cargo check -p
vera20k-sim-pathfinding -p vera20k-core --all-targets`
通过；pathfinding 测试 133 passed / 2 ignored（doctest
因 SSH 会话 rustdoc 软链 WinError 448 未跑，同前）；
rustfmt 只跑 core.rs。

## 兼容身份（2026-12-26，feature/compat-identity）

上游现有机制摸底：LAN 握手 `LanCompatibility` 四个 u32 wire 字段
（rules/ai/art 原生 INI 哈希 + EX_INFO_VERSION），join 时比较不一致
拒绝；存档 `GameSnapshot` 信封（layout 描述哈希 + RulesCompatibility
+ map/rules 哈希），加保存字段须登记 snapshot migration HISTORY；
回放 JSON 诊断日志 `ReplayHeader`（version/seed/map/rules_hash）+
`ReplayStartup`（checkpoint 或 frame-zero 重建，initial_hash 校验）；
world_hash 有条件折叠先例（bridge-lock-v1）。

设计：`IronMarshalConfig` 规范串 `ironmarshal-sim-v1;...`（全部
opt-in 开关+参数，alpha/beta 整数四分之一单位，固定序）FNV-1a64
指纹；全关指纹 0 = 上游身份，任一机制开启指纹非零且互异。
挂载：存档头 `ironmarshal_sim` + 配置本体进 Simulation 序列化
（拥堵定价不再 serde(skip)，读档恢复配置，头与世界指纹不一致
拒绝；migration HISTORY 新增 writer 0x855B_B319，老存档读全关）；
回放头 `ironmarshal_sim`（0 时省略，旧日志可读）+ startup 记录
完整配置，播放按记录配置重放/校验 checkpoint 指纹；world_hash
指纹非零时折叠 `ironmarshal-sim-v1`+指纹——**opt-in 配置的
final_hash 因此与此前 BENCH 记录不同一次**（flat120 adaptive
到达 135 不变，final_hash 变为 `b4f5a47e42f4386f`，指纹
`8b87e4b372dee949`）；LAN 握手无扩展字段，指纹折叠进 rules 词
（0 为恒等），但游戏内尚无机制开关，LAN 当前恒传 0——开关落地
时 join/host 比较处须传入真实指纹，此为已知限制。

验证：默认关四组 hash 逐字一致（flat120 `cd280674714a981d`、
Potomac `3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、Death
`2f0564cb3d487924`，`ironmarshal_sim=0000000000000000`）；
pathfinding 测试 136 passed/2 ignored（含指纹三单测：全关 0、
六变体互异、配置往返）；存档单测
`ironmarshal_mechanism_config_survives_save_load` 通过；
snapshot history 测试 19/20（classified-cameos 转换通过；
brutal-queues 老 fixture 转换仍 UnexpectedEnd，该测试在 fork
main 上因 layout 未登记已失败，本轮修复其余三项，遗留待查；
并行跑需 RUST_MIN_STACK 放大否则转换测试栈溢出）；
`cargo check -p vera20k-sim-pathfinding -p vera20k-core
--all-targets` 与 `-p vera20k --all-targets` 通过（doctest
WinError 448 未跑，同前）。

## 语义三决策 + 车队所有权改造（2026-12-26，feature/convoy-ownership）

Logan 批准决策包推荐：(1) 停火接受 M4e 版（只压被动索敌，
显式攻击命令永不覆盖）；(2) 车队所有权改成玩家新命令取消
yield 并退出车队；(3) 定价默认开启候选带 `--faction` 只数
友军（保进攻意图，代价矩阵已量化：crossing 到达 -3.7%，
标红清零）。

命令系统摸底：玩家/house 指挥官/Wasm module 命令统一经
`apply_command_with_overlays` 接收器（`CommandSender::Player/
HouseOrder/ModuleOrder`，`Command::ordered_object()` 给出被
命令单位）；机制命令（convoy 横移/恢复、disperse）直调
`set_unit_destination` 旁路接收器。无现成命令序号/来源字段，
但也不需要 epoch 状态：接收器就是 owner 意图的单点入口，
在命令成功应用后同步调用
`BridgeLockState::cancel_yield_for_owner_order(stable_id)`
删除该单位 yielded 记录，下一 tick 的棘轮/恢复不再触碰它；
被拒命令不取消；Select/编组等无 ordered_object 的命令不
取消。无新序列化字段（yielded 列表本就进存档/哈希），无
snapshot migration。原版 AI 队伍脚本不经接收器下令，不触发
取消（其重下令仍可能被恢复覆盖，属脚本层语义，未改）。

兼容指纹：convoy 语义变化，按规范串注释 bump
`ironmarshal-sim-v1` -> `ironmarshal-sim-v2`（canonical 前缀
+ world_hash 折叠标签）；全关指纹仍 0=上游身份，默认存档/
回放不受影响；旧 opt-in 存档指纹不匹配将被拒绝而非静默
换语义。opt-in 配置 final_hash 因此再变一次（到达数字不变）。

验证：单测 `owner_order_cancels_convoy_yield`（yielded 单位
owner 命令取消、未 yield 单位 no-op、取消后 convoy_moves 不发
恢复、另一 yielded 单位正常恢复）；pathfinding 测试 137
passed/2 ignored；`cargo check -p vera20k-sim-pathfinding
-p vera20k-core --all-targets` 与 `-p vera20k --all-targets`
通过（doctest WinError 448 未跑，同前）。默认关四组 hash
逐字一致（flat120 `cd280674714a981d`、Potomac
`3f9a6226fb213b17`、BayOPigs `e9dac7df8fbd5f9f`、Death
`2f0564cb3d487924`，请求 388074/延后 280617）。可信格：
Potomac 友军 convoy 74/0/26 flips 2 请求 1650；amazon 友军
adaptive（82,70↔103,70）93/0/7 flips 20；Hills 友军
adaptive 63/0/37 flips 10 请求 15381；flat120 adaptive
135/11/54。

## 游戏内开关 + LAN 真实指纹（2026-12-26，feature/ingame-switch）

设置体系摸底：VERA 自有房间选项已有先例
（`no_harvester_auto_attack`/`extra_upgrade_crates` 等）——
`GameOptions`（模拟层，`serde(default)`）←
`SkirmishLaunchOptions`/`SessionOptions`（启动/会话通路）←
遭遇战 Game Options UI（`SkirmishControlKey` 目录决定可见控件，
分页）与房间 Game Options UI（`SESSION_CHECKBOXES`，房主可改、
客人只读）；房间选项经 LAN `StockRoomSettings` 投影同步给客人；
会话选项持久化进 VERA.INI `[Skirmish]` 与 saved setups；
`initialize_skirmish_launch_houses` 是唯一
`install_game_options` 点（帧零，sim 在手）。已有 Pathfinding
复选框是 VERA 改进寻路 vs retail 寻路，语义不同，未复用。

开关落点：`ironmarshal_pathfinding`（默认关）沿同一通路全链
接入——遭遇战 Game Options 新控件「IronMarshal Pathfinding /
铁帅寻路增强」（en/zh-CN 文案，ALL 目录可见、分页显示）、房间
Game Options 右列新复选框（房主决定、随房间 options 同步、
客人只读、变化触发 material-change 发布）、VERA.INI
`[Skirmish] IronMarshalPathfinding` + saved setups + play
profile 设置目录、spawn INI `[Settings] IronMarshalPathfinding`。
开启语义 = `IronMarshalConfig::adaptive_faction_preset()`，
与 sim-bench `--adaptive --faction` 逐项等价（yield 0.5、
interface period 900+hold+trip 48+density 26、bridge-lock+
holdfire+setback 4+clear 6+disperse+convoy+priority、定价与
桥 faction 均开、拥堵场关）；内部参数不暴露。帧零在
`install_game_options` 后 `apply_ironmarshal_config(preset)`；
`fold_game_options` 开启时折叠 `ironmarshal-pathfinding-v1`
（关时不折，默认 hash 不变）。存档新增 GameOptions 字段登记
migration writer（layout `0xC295_59DB`，after `0x855B_B319`，
老存档读关）；存档/回放指纹沿兼容身份轮自动跟随（配置本体
序列化、头指纹校验、回放 startup 记录）。

LAN：join 请求 compatibility 改传客人遭遇战会话开关的真实
指纹（`compatibility_for_switch`，指纹仍折叠进 rules 词）；
房主以房间开关比对，只在可证明不一致时拒绝（客人请求恰等于
相反开关状态的 compatibility），拒绝原因 6（客人侧已有
「规则不同」可读 modal）。限制：折叠词无法单独读出客人开关，
客人 INI 与房主不同（匹配 neither）时放行，靠房间 options
同步开关 + rules agreement 结算；房主加入后改开关经 options
同步给客人采纳，握手只做加入时门控。无法实机双开验证，
靠单测 + 代码审查。

验证：`cargo check -p vera20k --all-targets` 通过；单测
`ironmarshal_adaptive_faction_preset_is_the_ingame_switch`
（预设非默认、开关开=预设指纹/关=0、经两 state 往返合并
等于预设）与 `ironmarshal_switch_mismatch_is_refused_at_join`
（同状态通过、异状态拒绝、INI 不同放行）通过；pathfinding
138 passed/2 ignored（doctest WinError 448 未跑，同前）；
snapshot history 布局测试通过；游戏本体 fast 构建
（vera20k + sim-bench）通过。默认关四组 hash 逐字一致
（flat120 `cd280674714a981d`、Potomac `3f9a6226fb213b17`、
BayOPigs `e9dac7df8fbd5f9f`、Death `2f0564cb3d487924`，
请求 388074/延后 280617，`ironmarshal_sim=0`）。默认仍关，
默认开启只剩 Logan 拍默认组合与范围。

## M5a ai-bot 骨架（2026-12-26）

`bots/ironmarshal-bot/`：Rust Wasm 座位 bot（SDK git 依赖锁定
rev 6cba7d87，开发机新装 wasm32-unknown-unknown target）。
`src/decision.rs` 纯决策核心（HFSM develop/attack/defend、
不屯兵硬规则、建造序/效用评分，整数确定性）+ `src/lib.rs`
SDK 适配层。建造序电/兵营/矿/重工/雷达/二矿/实验室/防御，
矿车 2/矿场，进攻阈值 18、预留 25%、冷却 900 帧，战斗生产
上限 24 停产。公平自限只读 Visible，bot_audit 全零。盟/苏/尤
三阵营（尤里 MCV 名不符时 deploy 兜底逐载具试展开）。

sim-bench --bot 验收（watchers 1，40000 tick）：amazon seed1
normal 未分胜负存活（spent 39952，AI spent 71184，bot 建筑
损失 2/AI 0，ops_max 21088/500000，stopped=no，audit 全零）；
Dustbowl seed7 easy 存活（spent 32773 vs AI 37117，AI 建筑
损失 2）；amazon 4 bot 座位 20000 tick 全 stopped=no、audit
全零（尤里座 spent 40113 并击毁一盟军 bot）。15v15 场景
sim-bench 地图电脑数上限（amazon 至多 4）无法复现，以 4 bot
座位替代。强度仍弱于游戏 AI（经济节奏与波次质量），M5b
经济深化/M5c 微操跟进。默认关抽查 flat120 84/4/112
hash cd280674714a981d、Death 请求 388074 hash
2f0564cb3d487924 不变；cargo check pathfinding+core 通过。

## M5b 经济深化（2026-12-26）

bot 经济/构成强化：矿车 3/矿场（上限 12）、建造序扩至
三矿/三重工/双兵营/四矿（余钱 surplus 转建筑）、生产队列
加深至 5 且 train 每访执行（队列不空转）、矿场贴最近已见
矿石放置（扩张效用）、闲置矿车回矿、矿车受威胁派 4 单位
护卫、按可见敌构成补防空（HTK/FV/YGAT）与步兵上限浮动、
进攻阈值随钱/矿场数浮动（18 起、冷却 1200 帧）、不屯兵
上限 36。公平自限仍只读 Visible/seen_by。

验收（sim-bench --bot，同 M5a 场景）：amazon seed1 normal
**bot 获胜**（tick 39305 AI 被击败；spent 77323 vs AI 62200，
M5a 为 39952 vs 71184 未分胜负；单位损失 97/64、建筑损失
1/27，ops_max 67651，audit 全零）；Dustbowl seed7 easy
spent 71542 vs 35441（M5a 32773 vs 37117），AI 建筑损失 6
（M5a 2），bot 建筑损失 0，ops_max 57201；amazon 4 bot 座位
20000 tick 全 stopped=no、audit 全零、ops_max ≤70229。
调参教训：建筑预留金（money<3500 暂停战斗生产）会饿死军队
被 AI 推平，已回退；队列计数须区分矿车与战斗单位，否则
矿车被战斗队列挤掉。默认关抽查 flat120 84/4/112 hash
cd280674714a981d 不变。遗留 M5c 战术微操（编组/集火/残血
后撤）、M5d 危机/ETA；建筑数仍停在 9（建造序后段推进慢，
放置/前置待查）。

## M5c 战术微操（2026-12-26）

定版为**防守微操**：Defend 模式下残血载具（HP<25 且敌在近旁）
脱离回主基地（1800 帧超时/回血 70 归队），健康部队效用集火
可见残血进攻者（HP<60，目标变更或 450 帧才重发令）。公平
自限仍只读 Visible，决策核心整数确定性。

进攻微操经 amazon 消融全部否决（M5b 基线 bot 胜 tick39305、
损失 97/64）：编队拆单（前排/防空居中/远程后排/步兵侧翼）
117/33 未胜——分批到达被逐个吃掉，抱团才是正解；集火追
残血 165/31；残血+整波撤退 136/42（转身挨打丢势头）；
建筑 kind 权重改波次目标 144/36；进攻期全 micro 甚至 bot
被击败。教训：attack-move 抱团的自带索敌已是强基线，微操
令打断它就是负收益；微操只放在防守（敌来我家、距离短、
目标明确）才划算。

验收（sim-bench --bot，同 M5b 场景）：amazon seed1 normal
**bot 更早获胜**（28681 帧 AI 被击败，M5b tick39305；spent
57219 vs 48690，单位损失 **50/54**，M5b 97/64；建筑损失
1/21，ops_max 67651，audit 全零）；Dustbowl seed7 easy 与
M5b 逐项相同（spent 71542 vs 35441，AI 建筑损失 6，bot 0，
防守微操未触发）；amazon 4 bot 20000 全 stopped=no、audit
全零、spent 38503–42362/座、ops_max ≤102345（一座建筑
损失 3，防守交战轨迹变化）。默认关抽查 flat120 84/4/112
hash cd280674714a981d 不变。遗留 M5d 危机/ETA、M5e 打法包
（见 AI-DESIGN，防盲用护栏）；单种子结论，进攻微操若重试
须多场景矩阵验证。

## M5e-1 骚扰矿区 + 空军一击脱离（2026-12-26）

按 TACTICS-RESEARCH 2.1/2.2 与防盲用护栏实现：敌情记忆
（可见矿车/矿场位置+时间戳，2700 帧过期）、骚扰独立 squad
（≤全军 20%、预备队 ≥25%、时限 900、冷却 2700、单局 ≤6、
护卫 >1.2 倍/损失过半/防守模式退出，主力波次排除骚扰队不
打断抱团）、快速空军生产与一击脱离（盟军 ORCA/尤里 DISC，
苏军基洛夫慢速除外；弹药空/HP 损失 >25%/900 帧返航，
冷却 1800、单局 ≤8）。公平自限 Visible，audit 全零。

消融（sim-bench --bot，多种子）：骚扰单开 amazon seed1
24059 帧胜（基线 M5c 28681，损失 33/40），但全开 amazon
seed7 31155 帧败（双关存活 spent 78024）、seed13 混合；
按护栏收紧门槛（全军 ≥32 且波次后 1200 帧内）后骚扰基本
不触发，amazon1/7/13、Dustbowl7easy 与基线逐项相同——
骚扰在此 bot 强度下多种子负收益，保留代码与紧门槛，
待 M5d 影响力地图选点后重估。空军：4 bot 座位尤里座
出击 3 次（wing 2/4/4）全部返航 HP 损失 0，4 座 audit 全零
ops_max ≤110548；盟军 1v1 bot 19273 帧败与双关逐项相同
（既有盟军经济弱，未触发空军）。Dustbowl13 双关/全开均
20533 帧败（既有弱格）。默认关抽查见下。遗留 M5d 危机/
ETA+影响力地图、M5e-2 防守伏击/双路/围魏救赵。

## M5d 危机/ETA + 影响力地图（2026-12-26）

影响力地图（决策核心整数）：单位战力=造价×HP%×克制%，敌情
影响力 2700 帧线性衰减，战区数效用（小图/小军 1 区，大图
大军至多 4 区，兵力不足合并）；骚扰选点加 IM 门（squad 战力
须 > 目标点衰减敌影响力 1.25 倍）。危机预警：可见敌战力
（基地 30 格内）> 本地防御 1.5 倍、敌 ETA < 预备队 ETA、预计
损失 > 转移成本 1.5 倍且有安全矿区目的地时，卖基地打包 MCV
提前转移（不等残血）、全军护卫、到达展开，单局至多 2 次；
判定每 3000 帧日志。ETA：距离/速度估算 + 引擎只读瓶颈接口
`IronMarshalContested`/`IronMarshalBottleneckWait`（house 命名
属性，append-only ABI 名单，只读不改模拟，兼容指纹不 bump；
桥锁关时读 0，bot 日志实证 contested=0 wait=0）。

验收（sim-bench --bot）：amazon seed1 normal 28681 帧胜、
spent 57219 vs 48690、损失 50/54，与 M5c/M5e-1 基线逐项
相同；Dustbowl seed7 easy spent 71542 vs 35441、AI 建筑
损失 6，逐项相同；amazon seed7 存活 spent 78024、seed13
存活 spent 81016、Dustbowl13 20533 帧败（既有弱格），均不
劣于基线；4 bot 座位 20000 全 stopped=no、audit 全零、
ops_max ≤166785。危机判定日志运行（enemy_power/contested/
wait/relocations），本批对局无误触发转移（relocations=0，
敌军未形成压倒性近基地集结）；转移路径靠代码审查+判定
日志，未有实局触发证明，如实记。骚扰 IM 门下仍基本不触发
（紧门槛保留，消融与基线逐项相同）。默认关抽查 flat120
84/4/112 hash cd280674714a981d、ironmarshal_sim=0 不变。
遗留 M5e-2 防守伏击/双路/围魏救赵、危机转移实局触发验证。

## M5e-2 防守伏击/双路进攻/围魏救赵（2026-12-26）

squad 级任务调度，不打断 attack-move 抱团（M5c 教训），护栏
按 TACTICS-RESEARCH：预备队 ≥25%、打法占用合计 ≤40%、敌情
记忆 2700 帧过期、时限/冷却/单局次数上限、失败退出、Visible
自限。防守伏击：IM peak 选点、squad 战力 ≥1.2 倍预期敌前锋、
≤12 单位、等待 1800 帧、单局 ≤4 次。双路进攻：总战力比
≥1.4、偏师 ≤35%、主力单独 ≥0.9 倍敌战力、两路 ETA 差
≤450 帧、单局 ≤3 次、偏师损失过半或遇强敌退出合流。
围魏救赵：换家收益 > 回防收益 1.3 倍、MCV 在险禁止、
2700 帧未迫回援转回防、单局 ≤2 次。

验收（sim-bench --bot，全开 vs 全关消融基线；全关复现 M5d
基线逐项）：amazon seed1 normal 全开 27357 帧胜（全关
28681）、spent 51892 vs 45308、损失 44/47（全关 50/54），
伏击触发 1 次。Dustbowl seed7 easy 全开 spent 70710 vs
36366、损失 94/30、AI 建筑损失 5（全关 71542/35441、77/29、
6），伏击触发 1 次，此格伏击负收益。amazon seed7 normal
存活 spent 74953、损失 85/51、AI 建筑损失 13（全关 78024、
128/31、5），伏击触发 2 次。amazon seed13 normal 存活
spent 80740（全关 81016），伏击 1 次+围魏 1 次成功退出；
围魏单开此局未触发、与全关逐项相同（全开触发为伏击改变
状态后的下游）。Dustbowl seed13 easy 全开 34303 帧胜、
spent 60324 vs 31639、损失 49/48（全关存活 67139/40194、
81/40、AI 建筑损失 12），双路触发 1 次（偏师 5 存活 2 退出）。
4 bot 座位 20000 全 stopped=no、audit 全零、ops_max
≤145284，伏击多座触发。逐打法消融：伏击单开 amazon 两格
正收益、Dustbowl7 负收益、Dustbowl13 未触发逐项相同，净
保留不收紧（多种子 2 正 1 负 1 中性，单格负收益记录在案）；
双路单开仅 Dustbowl13 触发并转胜、其余逐项相同；围魏单开
四格均未触发逐项相同，仅全开 amazon13 触发成功 1 次。
audit 全局全零，ops_max 全局 ≤145284（上限 500000）。
默认关抽查 flat120 crossing 84/4/112、final_hash
cd280674714a981d、ironmarshal_sim=0 不变。遗留 M5e-3
英雄/限定风筝/防守诱敌、危机转移实局触发验证、盟军经济弱。

## M5e-3 英雄/限定风筝/防守诱敌（2026-12-26）

squad 级打法，护栏按 TACTICS-RESEARCH 2.3/2.6/2.8：预备队
≥25%、打法占用 ≤40%、时限/冷却/单局次数上限、Visible 自限。
英雄：实验室后生产（谭雅/鲍里斯/尤里，尤里 YURIPR 兜底 YURI），
单独编组不进抱团，掩护 ≤全军 15%，HP<40% 或掩护全灭必撤，
出击目标为可见且价值 ≥ 英雄造价的建筑，单局 ≤6 次；技能无
专用 SDK 命令，attack-move/attack 即引擎技能触发，如实记。
限定风筝：只防守期、高级/防空载具（主战载具须射程实读满足
射程差 ≥2 且速度不劣），450 帧评估、HP 损失 >25% 退出。
防守诱敌：防御建筑 ≥2 成口袋，15–40% HP 载具佯退引敌进
防御半径，450 帧无追击放弃、HP<15% 全速脱离，单局 ≤6 次。

验收（sim-bench --bot，全开 vs M5e-2 基线逐项相同）：amazon
seed1 normal 27357 帧胜 spent 51892/45308 损失 44/47；Dustbowl
seed7 easy spent 70710/36366 损失 94/30 AI 建筑损失 5；amazon
seed7 存活 spent 74953 损失 85/51 AI 建筑损失 13；amazon
seed13 存活 spent 80740；Dustbowl13 34303 帧胜损失 49/48；
4 bot 座位 20000 全 stopped=no、audit 全零、ops_max ≤180044。
三项在本批均未触发，原因实测：建筑数停在 9、实验室未建成，
英雄前置不满足（无实验室时排队尝试被接受但永不产出，已恢复
实验室门槛避免无效排队）；风筝探针 own_range=0 enemy_range=0
（SDK Range 读数不可用）且 own_speed 6 < enemy_speed 7，门槛
不满足；防御建筑 <2，诱敌口袋未成型。逐项消融（全关/英雄
单开/风筝单开/诱敌单开/全开 × amazon1/amazon7/dust7）与基线
逐项相同，中性保留，待建筑序/放置修复（实验室与防御建筑能
落地）后重估触发收益。audit 全局全零，ops_max 全局 ≤180044
（上限 500000）。默认关抽查 flat120 crossing 84/4/112、
final_hash cd280674714a981d、ironmarshal_sim=0 不变。遗留：
建筑放置停滞（建筑数 9）、危机转移实局触发验证、盟军经济弱。

## M5f building placement stall fix (2026-12-26)

Root cause (probe logs, amazon seed1): buildings stuck at 9
(pow/bar/ref/war/rad/def/lab 2/1/2/2/1/0/0), money piling to 12551.
Placement itself never failed (place ok 8, fail 0, no-candidate 0).
Defense structures have their own factory queue
(`Factory_Defense_Ready/Queued/Type`); the bot only polled the
building queue, so the first ready defense was never placed, its
queue stayed full, and every later defense queue attempt was refused
asynchronously (`OrderRefused` cmd 9, reason 6 = QUEUE_FULL) while
`order()` returned Ok synchronously -- the refusal-streak skip never
fired and the build order stalled at the defense entry forever.

Fix: poll and place the defense queue; per-entry busy check against
its own factory queue (defense vs building, incl. low-power and
surplus paths); lab moved before defense in the build order; queue
watchdog (same entry queued >=90 frames ago, nothing queued/ready,
money >=2000: failed attempt, skip entry 1800 frames after 3);
placement search radius expands with failures; status log now shows
building breakdown and place ok/fail/no-candidate counters.

Acceptance (sim-bench --bot, 40000 ticks unless noted):
- amazon seed1 normal: win tick 35441 (baseline 27357), buildings 30
  (def 8, lab 1), spent 114631 vs 45409, losses 37/51 (baseline
  44/47), hero sorties triggered. Later win, better exchange.
- Dustbowl seed7 easy: buildings 25 (def 6, lab 1), spent 78824 vs
  35946, losses 45/17, AI buildings lost 1 (baseline spent 70710,
  losses 94/30, AI buildings lost 5) -- exchange much better, fewer
  AI buildings killed.
- amazon seed7: alive, buildings 25, spent 111943, losses 62/48,
  AI buildings lost 9 (baseline spent 74953, losses 85/51, AI bld 13).
- amazon seed13: alive, buildings 25, spent 111875, losses 72/25,
  AI buildings lost 3 (baseline spent 80740).
- Dustbowl seed13 easy: alive (baseline win 34303), buildings 25,
  spent 71354, losses 33/34, AI buildings lost 12.
- amazon 4 bot seats 20000: all stopped=no, audit all zero,
  ops_max <=219742, buildings 18/17/10/14, hero and lure triggered.
- Default-off flat120 crossing 84/4/112,
  final_hash cd280674714a981d, ironmarshal_sim=0 unchanged.
- bot_audit all zero everywhere; ops_max <=219742 of 500000.

Trade-off recorded: unblocking the build order spends far more on
economy/defense and wins later on amazon seed1 / not at all on
Dustbowl13 within 40000, with consistently better unit exchange.
Hero/lure now trigger; kite still gated by unavailable SDK range
readings.

## Bot difficulty tiers (2026-12-26)

Seat house `Difficulty` (0 easy / 1 normal / 2 hard, read once in
`start()` via the named property) selects one parameter row in
`decision::tier_params`; tiers only tune decision parameters -- no
money, no fog cheat, no production-rule changes, `bot_audit` all
zero on every tier. Hard doubles as the Marshal tier (AI-DESIGN
plan A: single file, room difficulty is the input).

- Easy: attack base 24, hoard cap 32, wave cooldown 2400, reserve
  35%, harvesters 2/refinery (cap 8), infantry cap 6, queue cap 3,
  surplus conversion at 9000, no playbook (harass/air/ambush/dual/
  wei-jiu/hero/kite/lure all off), acts every other visit.
- Normal: exactly the pre-tier parameter set.
- Hard: same wave tempo as normal (18/36/1200/25% -- earlier/smaller
  waves 15/750 and later/bigger 20/900 both lost amazon seed1 in
  tuning, as did build+strategy every visit), playbook all on with
  relaxed gates (harass min army 24 vs 32, IM factor 1.0 vs 1.25,
  air/hero money 2000 / army 14 vs 3000/18 and 2500/16), harvester
  cap 14. Guardrails unchanged.

Acceptance (sim-bench --bot, amazon, `--difficulty <tier>,normal`,
40000 ticks, watchers 1):
- seed1 easy: alive, no win, buildings 25, spent 80558 vs 70388,
  losses 50/29, ops_max 140606.
- seed1 normal: win tick 35441, buildings 30, spent 114631 vs
  45409, losses 37/51 -- item-for-item the M5f baseline.
- seed1 hard: win tick 38186, buildings 31, spent 132013 vs 65626,
  losses 52/68, ops_max 110019.
- seed7 easy: alive, spent 80307, losses 46/45, AI buildings lost 14.
- seed7 normal: alive, spent 111943, losses 62/48, AI buildings 9.
- seed7 hard: alive, spent 105676, losses 53/39, AI buildings 10.
- Default-off flat120 crossing 84/4/112,
  final_hash cd280674714a981d, ironmarshal_sim=0 unchanged.
- bot_audit all zero on every tier; ops_max <= 141560 of 500000.

Gradient read: easy is clearly weaker (spent ~80k vs ~112-132k, no
win on seed1). Hard vs normal is not a clean gradient on two seeds:
hard spends more and wins seed1 later, spends less with a better
exchange on seed7. Single-seed wave timing is chaotic (see tuning
above); hard differentiation is currently modest and mostly in
playbook gates. More seeds / a hard-specific tempo that survives
ablation are follow-ups, recorded honestly rather than claimed.

## Playtest fixes (2026-12-26/27, feature/playtest-fixes, stacked on bot-tiers)

Logan live-play feedback, three batches: building density /
superweapon loss, power overbuild, production/refinery exits sealed,
passive production, no expansion; harvester strikes, sell-to-unblock,
blow-bridge vs engineer-repair conflict, ally aid/coordination;
own army+harvesters jammed on a bridge (single-side jam fixable by
strategy); navy unseen, AA rarely built, air only occasional raids.

Implemented (decision.rs gates + lib.rs adapter):
- Placement: wider ring, spacing penalty, south exit-corridor
  penalty for production/refinery (soft, cramped starts still place).
- Power: margin cap 150 -- POWER entries skipped above it.
- Production: deeper queue attempts, surplus conversion at 4500,
  harvester queue counted against target (overshoot fix).
- Expansion: MCV queued at money>=4000/refineries>=2/army>=16,
  driven to remote seen ore and deployed (VERA expand_bases
  behaviour reference). Not triggered in bench (money rarely piles
  that high); gate/logic in place, live verification pending.
- Harvester strike: same-cell >=450 frames re-dispatched to ore.
- Sell blocker: vehicle ready >=600 frames + own building in exit
  corridor -> sell cheapest blocker (utility gate). Exit blocked 0
  in bench after corridor placement.
- Bridge doctrine: losing defense + >=3 enemy on deck + none own
  -> force-attack deck; engineer capture (bridge hut repair) only
  outside defend-losing and after 4500-frame post-blow lockout.
- Ally: aid detachment to ally building under visible attack
  (reserve kept); coordinated-attack logging when ally units are
  near the wave target (triggered in 3-bot run).
- Own congestion: stuck-cluster (>=6 same-cell >=300 frames, or
  >=4 on bridge) -> harvesters yield to yard, combat units scatter
  to regroup offsets and re-attack-move after 600 frames.
- Navy: waterside (float-passable seen cells) shipyard after radar
  + refineries>=3, fleet cap 4, sortie attack-move at >=3 ships.
- AA: enemy-air memory 9000 frames + standing floor after radar.
- Air: wing cap 6, normal gates money 2000 / army 14, queue filled.

Bench (sim-bench --bot, amazon, computers=2, difficulty
normal,normal, 40000 ticks; note this parameterisation differs
from the M5f/tiers runs, so same-parameter old-wasm comparison):
- seed1: alive buildings 25 spent 73897 losses 62/60, AI buildings
  lost 14 (old wasm: 21 / 72496 / 44/15, AI buildings lost 1).
- seed7: defeated spent 45730 (old: defeated spent 33849).
- seed13: defeated spent 53313 (old: alive spent 73883) -- worse
  cell, recorded.
- 3-bot amazon 20000: all stopped=no, audit zero, ally coordinated
  attack triggered, bridge repair dispatched.
- Naval sortie triggered in seed13 tuning run (3 ships); AA/air
  counts in status log (playtest2 line).
- Congestion adjust / expansion / sell blocker / blow bridge /
  ally aid: evaluated (counters in log), not triggered in bench.
- ops_max 325k-397k of 500000 (new scans throttled + budget guard
  + train count caching; an unthrottled first cut exceeded budget
  and stopped the bot -- fixed, recorded).
- bot_audit all zero; default-off flat120 84/4/112
  final_hash cd280674714a981d, ironmarshal_sim=0 unchanged.

## Bot tier UI entry (2026-12-27)
Skirmish computer-row dropdown now lists each bot three times:
IronMarshal Novice/Standard/Expert (zh: tier names in i18n
VERA:BotTierNovice/Standard/Expert), mapping to seat difficulty
easy/normal/hard. SkirmishAiRowType::Bot carries the tier;
launch packing, saved setup (in-memory row type) and persisted
row codes (tier native code; pre-tier saves read Standard) follow.
Room item_data reads as the tier difficulty; rooms still offer
no bots. Multiplier audit: bot seats already play the player's
Normal difficulty row (bot_uses_player_economy default on), so
tiers change only bot parameters, audit zero. Smoke: sim-bench
amazon seed1 3000 ticks tier easy/normal/hard logs match,
stopped=no, audit zero, ops_max <=91301; UI unit test
bot_row_types_carry_ironmarshal_tiers passes (tests_ui);
default-off flat120 final_hash cd280674714a981d unchanged.

## Combined arms (2026-12-27)
Playtest feedback: tank production not aggressive, too little AA,
Kirov group rushed the base and the yard did not relocate, no
multi-base expansion, single unit type; 4v4 relied on VERA AI.
Research + adaptation: docs/ironmarshal/COMBINED-ARMS.md.
Implemented: hoard cap 40, tank-core-first composition, support arm
(V3/Mirage/Magnetron ~1 per 6 main), AA/AT infantry ~1 per 2 basic,
conditional AA defense structures (remembered air >= 4), air-aware
crisis relocation (air power within 45 cells vs AA arm only, tanks
do not count as air defense; ground thresholds 60->40 power,
1.5x->1.2x), expansion gates money 3000/army 14/frame>12000/up to
3 yards, Soviet Kirov production with lab (cap 3), capital ship
second naval slot, combined composition status log + queued
counters. Ablated and reverted: queue depth 8 + surplus 3000 +
hoard 48 (spent 54725 vs 73897), strong AA ratio (13 AA / ~0 main
tanks), unconditional AA cannons in build order, ungated early
expansion MCV (drained opening economy).
Bench (sim-bench --bot, amazon, computers=2, normal,normal, 40000):
- seed1: alive buildings 25 spent 78515 losses 60, AI buildings
  lost 2 (playtest baseline 25 / 73897 / 62/60, AI buildings 14);
  expansion MCV queued at tick 39391, yards 1 at cutoff.
- seed7: defeated tick 16038 spent 25561 (baseline defeated
  spent 45730) -- worse cell, wave lost then defense failed.
- seed13: alive buildings 19 spent 62321 losses 91 (baseline
  defeated spent 53313) -- better cell.
- Composition seed1 end: veh/veh2/aa/support/inf/inf2 3/0/2/0/11/6,
  queued_vehicles 41 queued_aa 17; crisis air eval running,
  relocations 0 in bench (no air group), expansion queued once.
- ops_max <=400579/500000, bot_audit all zero, stopped=no.
- Default-off flat120 crossing 84/4/112 final_hash
  cd280674714a981d, ironmarshal_sim=0 unchanged.

## Bot hardening (2026-12-27, feature/bot-hardening)

Five fixes on top of combined-arms (main e7af5595d0):

1. seed7 wave discipline: wave cooldown 1200->2100 (hard 1500),
   reserve 25%->35% (hard 30%), waves require >=10 main vehicles
   and main*3>=army, AA replacement capped (want (air/4+2).min(6),
   main core 12 rebuilt before AA beyond floor 2), infantry basic+
   AA/AT share one cap, heavy threat (>=8 near / power>=64) recalls
   whole army, non-essential buildings pause while army<12 and
   money<3500. Root cause: infantry-inflated army launched
   infantry waves, second wave committed reserve 1200 frames later,
   AA queue starved armor (queued AA/vehicles up to 27/60).
2. Expansion really deploys: MCV prerequisite is war factory +
   service depot (NADEPT/GADEPT), not the battle lab -- the bot
   never built a depot, so every expansion MCV queue was refused
   (cmd 9 reason 4) and yards stayed 1. Depot added to both build
   orders, expansion saving (money>=2000, frame>10500, army>=14,
   refineries>=2) pauses non-essential buildings/combat queue,
   destination ore band 24-50 cells offset beside the ore, 4-unit
   guard escort, deploy alternating with ring-offset moves (with
   time to move). Yuri MCV type fixed YAMCV->PCV. seed1: expansion
   yard deployed tick 32536, yards=2 at 39016.
3. Crisis relocation really triggers: destination search radius
   was 32 cells but the filter demanded >=40 cells from the yard,
   so dest was always None. Now search 56, accept >=20 from yard
   and >=30 from peak, opposite-peak fallback; air gate pure
   (air_near>=2, air_power>=32, >1.2x AA defense near yard),
   ground gate enemy>=32 and (ETA or >2x defense); eval/dest-none/
   relocation counters in status, verdict log every 3000 frames,
   escort guards the MCV. Triggers: seed13 air crisis tick 27196
   (air_power 48, aa_defense 14, dest 23,69, MCV arrived 31711 but
   base still lost, buildings 0 at end); 1v3 hard ground crisis
   tick 10606 (enemy_power 58, defense 27, dest 22,120, MCV lost,
   defeated 11797). Trigger proven, survival not yet.
4. Allied seat: Americans cannot build GAAIRC -- their radar is
   AMRADR; without it radar/lab/defense never built (buildings
   stuck 7). Country detected at start, Americans use AMRADR.
   Allied build order (refinery2/power before radar, prism defense
   2 right after radar, depot), GGI target 6, wave threshold +4,
   Prism ratio 1:3. Ablated: 2 chrono miners/refinery starved
   income, reverted to 3/refinery all sides.
5. Ops throttle: threat merged into composition scan (deleted
   duplicate visible_threat scan), per-frame standing-count cache,
   playbook rotated over 3 visits, harvester care 150-frame
   cadence, placement/ore/composition pages cut. ops_max from
   312k-411k baseline to 175k-350k (seed5 349761 worst), all
   clearly below 400k/500k.

Acceptance (amazon, computers=2, normal,normal, 40000 ticks,
wasm sha256 8f21eb4a...; baseline = combined-arms):

| cell | result | buildings | spent | units lost | bldg lost | AI bldg lost | yards | ops_max |
|---|---|---|---|---|---|---|---|---|
| seed1 | alive | 21 | 57064 | 30 | 0 | 2 | 2 | 274386 |
| seed7 | alive (was defeated 16038) | 21 | 75583 | 56 | 0 | 10 | 1 | 178357 |
| seed13 | alive, buildings 0 (crisis) | 0 | 53370 | 56 | 17 | 0 | 1 | 178772 |
| seed2 | alive | 12 | 58845 | 52 | 10 | 4 | 1 | 229634 |
| seed3 | alive | 16 | 65800 | 47 | 3 | 8 | 1 | 175140 |
| seed5 | alive | 16 | 61950 | 22 | 5 | 0 | 1 | 349761 |
| seed11 | alive | 21 | 66674 | 38 | 1 | 4 | 1 | 178146 |
| Allied seed1 | alive, buildings 2 | 2 | 68412 | 69 | 23 | 0 | 1 | 264619 |
| Allied seed7 | alive | 21 | 85695 | 50 | 7 | 5 | 1 | 201372 |
| Allied seed13 | defeated 34918 | 0 | 52628 | 68 | 17 | 0 | 1 | 233233 |
| 4-bot seed1 20000 | all alive | 11/14/10/13 | 34075/38089/37424/33350 | 12/15/19/30 | 4/0/0/2 | - | - | 260138/178213/188498/151399 |

All bot_audit lines zero, all seats stopped=no. Honest leftovers:
seed13 crisis relocation triggers and MCV arrives but the base
still dies to the Kirov group; Allied seed13 still loses and
Allied seed1 ends with 2 buildings; expansion yards>=2 proven on
seed1 only in this set (MCVs en route in seed3/5/11/ally7).
Default-off flat120 crossing: arrived/dead/stuck 84/4/112,
final_hash cd280674714a981d, ironmarshal_sim=0.

## Crisis survival (2026-12-27)

Trigger was proven in bot-hardening; survival was not (seed13 air
crisis: MCV arrived 31711, buildings 0 at end; 1v3 hard ground:
MCV lost, defeated 11797). Fixes, all in the bot adapter:

1. Early warning rings: ground power tracked to 45 cells and air
   power to 70 (near rings were 30/45), so relocation starts while
   the MCV still has a head start. seed13 triggered 27016 (was
   27196) and arrived 28516 (was 31711).
2. Destination farther/safer: seen ore 35-60 cells from the yard
   and 45+ from the enemy peak, scored peak-distance first;
   opposite-peak fallback 40 cells (was 20/24).
3. Escort follows: guard reissued every 300 frames (was 900),
   pursuit intercept attack-moves onto the MCV cell when enemies
   are already on it.
4. Deploy unblocked: the whole-army escort surrounding the MCV
   blocked the deploy footprint -- seed13 arrived 28516 and deploy
   refused for 11000 frames (buildings 1, 9521 credits idle).
   Escort now scatters to a 12-cell ring before deploying.
5. Stop-loss sell (air crisis only): economy/production buildings
   around the doomed yard sold for rebuild funds; AA/defense stay
   to cover the exit. Ground crisis keeps its buildings -- selling
   them in 1v3 removed the fire buffer and the house died 54
   frames after relocating (ablated, reverted to air-only).
6. Post-move rebuild priority: near-yard counts drive power ->
   refinery -> AA defense (radar-gated, attempt-throttled; the
   un-gated version spammed refused AA queues and blocked war
   factory rebuild) -> barracks -> war factory ahead of the
   normal order for 12000 frames after arrival.

Acceptance (amazon, computers=2, normal,normal, 40000 ticks,
wasm sha256 f85572f0...; baseline = bot-hardening):

| cell | result | buildings | spent | units lost | ops_max |
|---|---|---|---|---|---|
| seed1 | alive, item-identical | 21 | 57064 | 30 | 271291 |
| seed7 | alive, item-identical | 21 | 75583 | 56 | 178357 |
| seed13 | alive, relocated+rebuilt (was buildings 0) | 14 | 66038 | 40 | 328698 |
| Allied seed13 | defeated 34918 (unchanged) | 0 | 52628 | 68 | 240360 |
| 1v3 hard seed7 | defeated 11753, MCV lost (was 11797) | 0 | 20764 | 47 | 164862 |
| 4-bot seed1 20000 | all alive, item-identical | 11/14/10/13 | 34075/38089/37424/33350 | 12/15/19/30 | <=278880 |

All bot_audit zero, stopped=no, ops_max < 400k. Default-off
flat120 crossing 84/4/112, final_hash cd280674714a981d,
ironmarshal_sim=0. Honest leftovers: 1v3 hard ground crisis still
loses the MCV (defense collapses 27 vs 58 before the far ring can
help); Allied seed13 unchanged; seed13 credits still pile
(13229) after rebuild -- train-side spend after relocation is
the next lever.

## Bot hardening 2 (2026-12-27)

Three leftovers from crisis survival: 1v3 hard MCV lost, Allied
seed13 defeated 34918, seed13 credits pile 13229 after rebuild.
Baseline reproduced item for item first (wasm sha256 f85572f0...).

1. Allied seed13 root cause was composition, not Grizzly-vs-Rhino
   micro: the advanced-vehicle money gate (2000) meant Prism tanks
   never queued (veh2 = 0 all match, money long under 1100), so
   the lab changed nothing. Allied advanced gate 2000 -> 700 and
   Mirage support ratio 1:6 -> 1:4. Ablated and reverted: GGI
   cap/target raise (army count inflated, wave fired early at
   10785, counterattack killed the yard; ally1 buildings 0,
   ally7 defeated 30992).
2. Credit pile: rich-spend -- at money >= 6000 with vehicle core
   under 20, vehicle queues ignore the hoard cap; at money >= 8000
   queue depth +3 (parallel queues drain the pile). seed13 credits
   13229 -> 6805, spent 66038 -> 72641, units lost 40 -> 35.
3. 1v3 hard: defense power now cost-based (was flat 9/unit, read
   153 vs enemy 34 at 9015 and hid the collapse); enemy-house
   convergence counted via Prop::Owner in the 45-cell ring;
   three-plus houses inside 25 cells bypass the power-ratio gate
   (doomed convergence); pack-up is two-phase (escort scatters to
   a 16-cell ring, yard sells 450 frames later, once only);
   crisis-insurance MCV queues when two-plus enemy houses
   converge. Trigger 10606 -> 8866. Honest result: still defeated,
   11882 (was 11753), MCV still never unlimboes -- probe showed
   yards 0 / mcv 0 for the full 900-frame window, i.e. the packed
   yard under fire never produces its MCV (repack cell blocked or
   selling mission interrupted; not distinguished). Ablated:
   70-cell ground ring (false relocations killed seed1/seed13),
   ground partial sell + 60-frame sell (defeated 10825), depot
   before radar (spent 20764 -> 13322, insurance MCV still never
   queued). Next lever is engine-side repack diagnosis or a
   pre-built second yard, not more trigger tuning.
4. Invalid-ref guard: type_range/type_speed/cost reads dereferenced
   -1 type refs and stopped the bot (seed13 stop_tick 31291,
   native AI took over); all type/weapon derefs now guard > 0.

Acceptance (amazon, computers=2, normal,normal, 40000 ticks,
wasm sha256 1c885f68...; baseline = crisis survival):

| cell | result | buildings | credits | spent | units lost | ops_max |
|---|---|---|---|---|---|---|
| seed1 | alive, item-identical | 21 | 11 | 57064 | 30 | 278778 |
| seed7 | alive, item-identical | 21 | 667 | 75583 | 56 | 178784 |
| seed13 | alive, relocated+rebuilt | 14 | 6805 | 72641 | 35 | 384616 |
| 1v3 hard seed7 | defeated 11882, MCV never unlimboed | 0 | 5013 | 18731 | 44 | 158453 |
| Allied seed1 | alive (was buildings 2) | 17 | 1470 | 85530 | 59 | 212262 |
| Allied seed7 | alive | 21 | 7 | 92468 | 52 | 259651 |
| Allied seed13 | alive (was defeated 34918) | 24 | 5 | 86370 | 15 | 287123 |
| 4-bot seed1 20000 | all alive | 11/14/10/12 | - | 34065/38091/36900/31791 | 10/15/20/30 | <=288923 |

All bot_audit zero, stopped=no, ops_max < 400k. Default-off
flat120 crossing 84/4/112, final_hash cd280674714a981d,
ironmarshal_sim=0. Honest leftovers: 1v3 hard still loses (MCV
repack under fire is the blocker, trigger now early); seed13
credits 6805 still highish; 4-bot seat5 ground crisis also hit
MCV-missing abort (house survived on remaining buildings).

## Repack fix (2026-12-27)

Root cause, three layers, all probed:

1. **Sell is not pack-up.** The bot packed its yard with
   `Order::sell` (SellBuilding). A bare sell of a construction
   yard is the player's sell cursor: refund + crew, no MCV
   (`qualifying_undeploy` needs an ArchiveTarget or the explicit
   undeploy route; engine test
   `a_modules_cell_click_undeploy_packs_up_a_claimed_yard`).
   Logan saw exactly this live: the yard was simply sold. The
   seed13 "relocation" MCV was the expansion MCV, not a repack.
   Fix: `Order::new(Command::UndeployBuilding, ...)` (SDK has the
   command kind, no constructor), which takes the
   delegated-redeploy route and converts. Refusal (MCVRedeploy
   off) or a yard still standing 1800 frames after the order
   aborts the relocation instead of freezing every job.
2. **Pack-delay jobs recalled the army onto the footprint.**
   During the 450-frame scatter delay train/build/strategy kept
   running and strategy defended the yard (own_near 8 at pack
   time). Fix: during the delay, re-scatter footprint blockers
   every 90 frames, defend from an 8-cell ring, skip jobs.
3. **Escort guard blocked the MCV exit.** Engine probe proved
   the MCV unlimboes (SMCV at yard+1,+1, hp 100, qualifying
   true); bot probe showed it alive but never moving, then
   dead: the whole army guarding the MCV clustered on its cell.
   Fix: escort attack-moves to the destination ahead of the MCV;
   pursuit intercept unchanged. Ablated: 150-frame pack delay
   (own_near 12, MCV died), guard-the-yard (own_near 9),
   40-cell convergence trigger (no earlier trigger).

Acceptance (amazon, wasm sha256 f99652fe...; baseline =
bot-hardening 2):

| cell | result | buildings | spent | units lost | ops_max |
|---|---|---|---|---|---|
| 1v3 hard seed7, teams 1,2,2,2, 20000 | **alive** (was defeated 11882), 2 relocations arrived | 8 | 26447 | 26 | 172007 |
| seed1 | alive, item-identical | 21 | 57064 | 30 | 278813 |
| seed7 | alive, item-identical | 21 | 75583 | 56 | 178819 |
| seed13 | alive, relocated+rebuilt | 13 | 70323 | 43 | 308474 |
| Allied seed13 | alive, item-identical | 24 | 86370 | 15 | 287158 |
| 4-bot seed1 20000 | all alive; seat5 relocation arrived | 13/14/10/11 | 34075/38093/37185/31501 | 10/15/29/30 | <=288958 |

All bot_audit zero, stopped=no, ops_max < 400k. No engine
change (probes reverted); default-off flat120 hash unchanged
(see below). Honest leftovers: 1v3 second relocation redeploys
near the old site and buildings stay low (8); seed13 buildings
13 vs 14 baseline.

## Upstream sync 2026-12-27

- Base: main b1144bed5b (PR #43, repack-fix merged). Upstream
  ecf6c1dad2..c3308ed8b3: 108 commits, 293 files (VERA AI behaviour,
  save-layout sharing, LAN Direct Connect, 0.5.3, Phobos MultiWeapon).
- Overlap with IronMarshal changes: 30 files; 4 real conflicts:
  lan_service_driver/lobby.rs (kept upstream send_join_request +
  DirectJoin, injected compatibility_for_switch ironmarshal switch),
  sim/snapshot.rs (kept upstream envelope macro, ironmarshal_sim added
  to header_tail in the same wire position), snapshot migration
  history (both writer lines kept plus merge writer 0x8CAE_1FA1
  after 0x8FD1_415D and 0xC295_59DB, adds nothing), header tests
  (both tests kept, legacy prefix now header-2).
- cargo check --locked passes. Pathfinding tests 138 passed /
  2 ignored (doctest WinError 448 SSH symlink limit, known).
  Snapshot history/envelope/ironmarshal tests pass.
- Default-off hashes unchanged: flat120 cd280674714a981d (84/4/112),
  Potomac 3f9a6226fb213b17 (20/6/74), BayOPigs e9dac7df8fbd5f9f
  (95/3/2), Death march 2f0564cb3d487924, ironmarshal_sim=0.
- Bot smoke (amazon, computers=2, normal,normal, 40000): seed1
  alive buildings 12 spent 53694 (upstream Original AI stronger:
  spent 68328, buildings 29; pre-sync bot 21/57064), seed13 alive
  buildings 15 spent 64629 relocations 2. Hard 1v2 (computers=3,
  teams 1,2,2, 20000) alive buildings 9. audit all zero,
  stopped=no, ops_max <= 263863.
## AI audit + 4v4 (2026-12-27)

Full audit: docs/ironmarshal/AI-AUDIT-2026-12-27.md. 4v4 setup:
sim-bench skirmish --watchers 1 --computers 8 --teams
1,1,1,1,2,2,2,2 (8-start retail maps: Death/PowdrKeg/Roulette).
Handicaps stated: Brutal = 50k start + 2x ore income; VERA AI =
1.25x ore income + fog-seeing commander + up to 7 war factories;
IronMarshal = player economy, Visible-only, audit zero.

Baseline (wasm f99652fe) vs upgraded (49a91f20), Death seed1:
4v4 Brutal all bot defeated 43425 -> 39677 (spent/seat 27-31k ->
27-32k); 4v4 VERA defeated 17741 -> 17741 item-identical (spent
23-28k vs VERA 56-71k); mixed 2bot+2VERA vs 2Brutal+2VERA lost
32683 identical. Other maps (upgraded): PowdrKeg vs VERA defeated
27138 (spent 34-43k vs 60-73k), Roulette vs Brutal defeated 32028,
Death seed7 vs VERA defeated 16138. No 4v4 win; early rush +
economy throughput are the measured gaps, not late-game tactics.

Upgrade (economy throughput, middle of ablation curve): hoard cap
40->46, wave cooldown 2100->1950, reserve 35->32%, harvester cap
12->18, surplus 4500->3500 targets ref/war/def 6/6/10, build
tails ref5/war5/def8, hard hoard 36->48 harvester 14->18.
Rejected: aggressive (hoard52/queue6/cooldown1800/reserve30:
amazon7 defeated, Brutal survival 27252), early-defense build
order (VERA survival 19291->17397), conservative cooldown/reserve
restore (amazon1 defeated).

Acceptance amazon computers=2 normal,normal 40000: seed1 alive
buildings14 spent57140 (sync baseline 12/53694), seed7 alive
19/65974, seed13 alive 16/58603 (baseline 15/64629). audit zero,
stopped=no, ops_max <=383734 across 4v4 seats.

## Early rush survival (2026-12-27)

Target restated by Logan: Brutal is beatable (strong players win
1v4 Brutal), so the goal is 4v4 vs Brutal won and single-seat vs
Brutal not outclassed -- economy multipliers are not an excuse.
Gradient added: 1v1 and 1v2 vs Brutal (amazon seed1).

Diagnosis from 1v1 Brutal logs: refineries stuck at 2, money
pinned at 0, power plants up to 6, lab standing with veh2/support
never queued (money gate), wave 1 at frame 18345 with veh 7-10 +
infantry 12 + AA queued 17/38 vehicles; counterattack then took
refineries/harvesters. Concrete decision gaps, not just income.

Changes (wasm a45c37e9): doomed-yard relocation bypass (enemy on
yard, overwhelming, yard_hp<50 or defense < enemy/4 packs
unconditionally; verdict log now carries doomed/defense/yard_hp);
ally aid team rescale (army>=12, aid>=3, threat>=3); insurance
MCV earlier (frame>4500, army>=10, money>=1200); economy-first
build order (refinery 3 + depot before lab/defense 2); wave
composition main vehicles >=14 (was 10); AA want cap 4 (was 6).
Rejected: single early defense structure before radar -- amazon1
buildings 14->4, 4v4 Brutal survival 39677->33289 (same direction
as the audit's defense-2 ablation); economy reorder alone --
amazon much better but 1v1 Brutal died 20856 (wave at 13155,
reserve 7, refineries gone by 18015), fixed by the wave/AA gates.

Acceptance (amazon computers=2 normal,normal 40000 unless noted;
audit baseline seed1 14/57140, seed7 19/65974, seed13 16/58603):
seed1 alive buildings25 spent76820; seed7 alive 25/69631;
seed13 alive 14/53925 (spent below baseline, buildings -2).
1v1 Brutal: alive at 40000, buildings9 spent65912 units_lost
43 vs Brutal 54 (pre-round: defeated 36560, spent52036, lost95).
1v2 Brutal: defeated 27480 with relocation arrival (pre-round
24107), spent47176.
4v4 Death seed1: vs Brutal all defeated 30877 (audit 39677 --
worse, honest), spent/seat 29-37k vs 81-85k; vs VERA all
defeated 20921 (audit 17741 -- better), relocations arrived on
all seats; mixed team lost 28910, bots died 19055/21067 first.
No 4v4 win yet. audit zero, stopped=no, ops_max <=318523.
Default-off flat120 crossing final_hash cd280674714a981d,
ironmarshal_sim=0, unchanged.

## Team play (2026-12-27)

Ally-aid root cause (probe): ally buildings ARE visible (shared
vision, seen 8-33/seat) but `NearbyEnemyCount` only counts enemies
inside the building's own Sight= radius -- worst_threat never
exceeded 1 in a whole 4v4, so the >=3 gate never fired (aids 0).
Fix: count visible enemy units within 12 cells of any ally
building, evaluate every 300 frames (was 900), cooldown 1350,
aid cap 8, no aid while own yard threatened (threat>2) unless
ally threat >=12, defend mode overridden only at ally threat
>=10. Relocation destination scores an ally-cluster bonus
(densest ally building anchor, +9000 within 15-45 cells);
rebuild queues two deep when money>=3000, refinery/war targets
2/2; wave target utility +4000 for enemy buildings near ally
units (joint timing). Counters: ally_seen_max/ally_threat_max/
ally_reloc in the playtest2 status line.

Ablation (Death seed1 4v4 survival): aid army gate 12 ->
Brutal 38255 / VERA 17568 / mixed team win 43133; gate 16 ->
33321 / 18131 / team win 43133; gate 20 -> 30301 / 19332 /
mixed lost 29508. Kept 12 (Logan benchmark is beating Brutal;
VERA cell worse than early-rush 20921, honest).

Acceptance (wasm f8a5a5b7): 4v4 Brutal all defeated 38255
(baseline 30877, aids up to 5/seat, threat_max 10, spent/seat
26-59k); 4v4 VERA defeated 17568 (baseline 20921 -- worse);
mixed 2bot+2VERA vs 2Brutal+2VERA team WIN 43133 (baseline
lost 28910, bots died first; bots still died, VERA allies
finished); 1v1 Brutal alive 40000 buildings8 spent49926;
amazon seed1/7/13 alive 25/76820, 25/69631, 14/53925 --
item-identical to early-rush baseline. audit zero, stopped=no,
ops_max <=387332 Brutal / 405711 VERA / 450042 mixed (two cells
over the 400k soft cap, under 500k hard). Default-off flat120
crossing 84/4/112 final_hash cd280674714a981d, ironmarshal_sim=0.
ally_reloc fired in the gate-16 ablation (1) but 0 in the kept
configuration's cells -- destination bonus is in, trigger not
yet exercised there.

## Superweapon SDK surface (2026-12-27)

Audit correction: the host+SDK superweapon interface already
exists end to end; no engine change, no ABI extension, compat
fingerprint not bumped (command surface use does not change sim
rules). Host: ext_modules/supers.rs find scope 8 SuperWeapons
(granted only, owner/type filter), props Type/Owner/Ready/
ChargePercent; orders.rs kind 19 LaunchSuperWeapon, target
Cell, value SuperWeapon type ref, same command receiver as the
player. SDK rev 6cba7d8: TypeRef::super_weapon,
Find::super_weapons, Order::launch_super_weapon, Prop::Ready
148, Prop::ChargePercent 149. The real gap was the bot never
building or firing supers.

Bot (lib.rs only): side table Soviet NAMISL/NukeSpecial +
NAIRON/IronCurtainSpecial, Allied GAWEAT/LightningStormSpecial
+ GACSPH/ChronoSphereSpecial (+ChronoWarpSpecial stage 2),
Yuri YAPPET/PsychicDominatorSpecial + GeneticMutatorSpecial
(no dedicated building in stock YR rules found; fire-only,
unverified). Build: playbook tiers only (easy neither builds
nor fires), lab standing, refineries>=3, building queue empty,
frame gate expert>=15000 / standard>=33000, attempts throttled
1800 frames (Factory_Building_Queued reads 0 during super
production; unthrottled retries spam QUEUE_FULL). Fire: scan
own granted supers every 900 frames, Ready + type match only
(paradrop/spy-plane grants excluded), 900-frame double-fire
guard. Offensive (nuke/storm/dominator/mutator): freshest
Visible-derived enemy intel (<12000 frames) else far influence
peak, never within 30 cells of own yard. Iron Curtain: yard
cell only under threat>=3. Chronosphere: yard cell, warp to
offensive target within 2700 frames. Counters sw_launches/
sw_refused (cmd 19)/sw_ready/super1/2 in playtest2 status.

Gate ablations (amazon): lab-time queue (money>=800, no frame
gate) seed13 defeated, seed1 spent 76820->52649 -- a
2500-credit building stalls the queue for tens of thousands of
frames. Frame>=36000+money>=1500+army>=24 never queued in 90k.
Frame>=33000+money>=800+army>=18 queued once at 52651, never
landed (money pinned 0, retries never re-aligned). Kept:
frame+lab+refinery only, expert earlier. Unthrottled ready
scan also shifted amazon (ops budget starvation); 900-frame
throttle kept.

Acceptance (wasm 0f3ee67f): trigger amazon seed1 hard,normal
90000 -- super buildings queued from 15001 (slot24) / 30181
(slot25), Iron Curtain launch tick 80206 target 114,96, nuke
launch tick 84706 target 119,63, both charge 100, no cmd 19
refusal; bot alive buildings17 spent106045, audit zero,
ops_max 374719. amazon normal,normal 40000: seed1 alive
20/57946 (baseline 25/76820, worse spent/buildings, losses
28), seed7 alive 23/71022 (baseline 25/69631), seed13 alive
18/64524 (baseline 14/53925) -- mixed, no defeats, audit zero,
ops_max <=286789. 4v4 Death vs Brutal: all defeated 38255,
item-identical to team-play baseline, audit zero, ops_max
<=390030. Default-off flat120 crossing 84/4/112 final_hash
cd280674714a981d, ironmarshal_sim=0. Charge time means
40000-frame cells almost never see a launch; superweapons are
a late-game lever, expert tier reaches them first.

## Multi-front special (2026-12-27)

Logan direction: RA3-style simultaneous pressure (VERA AI is weak
multi-front; its AA support is fog+team). Diagnosis: sector_count
was log-only with a hardcoded 120 span; harass needed army>=32 +
wave within 1200 + IM 1.25x and almost never fired; dual compared
own power to the WHOLE visible enemy army at 1.4x -- unreachable
in 4v4 across four houses; defend() recalled side squads; air
strike excluded slow air (Kirov) entirely and aircraft were never
produced at the money gates.

Changes (bot only): real map span from public start waypoints
(amazon 76 -> 2 sectors, Death 123 -> 4), sector assignment per
line, front_cap scheduling (main+1 small / 3 split / 4 large),
40% occupation + reserve>=25% guardrails on every side launch,
mf_peak simultaneous-lines counter in playtest2. Harass rescale:
army>=26 (hard 22), IM 1.0x, wave window 2700 (or dual/air
active), cooldown 1800, cap 8, squad picked nearest the yard
(reserve side, never steals the wave front), no routine-defend
recall/exit (heavy threat >=12 only). Dual rescale: local intel
influence instead of total enemy power, ratio 1.0/main 0.7, ETA
900, flank 25% cap 12, army>=30, flank target = fresh intel cell
or perpendicular feint offset, intact flank converges on the main
target at exit instead of retreating. Slow air may strike as a
simultaneous line under ground-front pressure (wing>=2).
Composition gap-fill: infantry-heavy enemy pulls support arm.

Ablations: v1 (above minus dual fallback) 4v4 Brutal 38255 ->
40340, amazon7 harass x2 fronts 2, dual/air 0. v2 lowering air
production money gates hurt amazon7 (buildings 24 -> 9) --
reverted. v3 dual fallback: dual fires amazon all seeds.

Acceptance (wasm 9349795f): amazon normal,normal 40000 seed1
alive 24/79563 dual2, seed7 alive 24/72922 dual1+harass2,
seed13 alive 20/67475 dual1 (superweapon baseline 20/57946,
23/71022, 18/64524 -- all better); mf_peak 2, sectors 2.
1v1 Brutal alive 40000 buildings8 spent49926 item-identical.
4v4 Death vs Brutal all defeated 40340 (baseline 38255, +2085;
harass 1, mf_peak 2, sectors 4, spent/seat 26-66k); vs VERA
17568 item-identical; mixed team LOST 43133 (baseline team win
43133 -- worse, honest; bots died 23257/36932, VERA allies fell
42452/43133). audit zero, stopped=no, ops_max <=401361 Brutal /
417756 VERA / 454848 mixed (one seat over the 450k soft cap,
under 500k hard). Air line still 0 triggers (aircraft production
money gates); peak simultaneous lines 2, not yet 3 -- dual needs
army>=30 which 4v4 waves rarely reach, harass+dual+air together
unproven. No 4v4 win yet.

## Air line + three simultaneous fronts (2026-12-27)

Logan direction: fix the zero-trigger air line and prove three
simultaneous fronts, without hurting the economy. Probe counters
first (airline status line: evals/block_money/money_max/queued/
order_err/ammo_max/strike blocks).

Diagnosis, three stacked blocks:
1. Production money gate never aligned: cost is paid over build
   time and ground/building queues pin credits near zero.
   amazon seed7 money 5356 at frame 3015 (before radar), <=401
   at every status line after the lab stood; Allied seat peak
   sample 1274 < 2000 gate. Same root as superweapon buildings.
2. Factory_Aircraft_Queued reads 0 while an airframe is in
   production (same quirk as superweapon buildings): v1
   no-money-gate + 900-frame requeue put eight Kirovs down the
   pipe, main vehicles fell to 3, waves stopped. This is also
   why multi-front v2 lowering the gate hurt amazon7 buildings
   24 -> 9.
3. Kirov Ammo reads 0 forever (unlimited bombs, ammo_max 0 with
   8 standing): the ammo gate would abort every slow-air sortie.
   And the Kirov drain delays armor recovery, wave 3 slips,
   the slow-air ground-front gate never opens -- circular.

Fix (bot only): no money gate, ONE aircraft at a time with own
pipeline accounting (delivered decrements, deaths do not, 12000
-frame stuck-pipeline watchdog), late-economy gate (radar +
lab for slow air, refineries >= 3, army floor, not defending),
wing target 2 slow / 4 fast. Slow air: ammo gate exempt,
sortie window 2700 (fast keeps 900 hit-and-run), intel window
2x validity with wave-target fallback. Combined-arms wave:
ready wing >= 2 substitutes for armor core (main >= 10 instead
of 14) so wave+dual+air can open together.

Acceptance (wasm 4c6323a4): amazon normal,normal 40000 seed1
alive 27/81366 air1 mf_peak2, seed7 alive 25/74400 air1
**mf_peak 3** (wave3+dual2 at 36195, air strike 36286 wing2,
returned hp_loss 0), seed13 alive 23/77817 air1 mf_peak2 --
all better than multi-front baseline (24/79563, 24/72922,
20/67475). Allied seat amazon seed7: was defeated, now alive
19/72670, air strikes 6, mf_peak 3 (fast air works). 1v1
Brutal alive 40000 buildings8 spent49926 item-identical.
4v4 Death vs Brutal all defeated 40340 item-identical to
multi-front baseline (air never queues there: only one seat
reached radar evals, economy crushed early -- air is a
late-game lever like superweapons); mixed team lost 43133
item-identical, so the mixed turn-negative is not air or
multi-front drain in that cell (bot seats die early spent
11k/29k vs VERA allies 115k/67k). audit zero, stopped=no,
ops_max <=407033 (4v4) / <=264576 amazon. Default-off flat120
crossing 84/4/112 final_hash cd280674714a981d,
ironmarshal_sim=0. No 4v4 win yet.

## 4v4 early survival + economy throughput (2026-12-27)

Diagnosis (Death seed1 baseline reproduced: all defeated 40340,
spent/seat 26-66k vs Brutal 106-127k): every seat crisis-
relocates by frame ~14600 (9316/12916/13006/14626), second
relocations follow; the Allied seat arrived 14686 and was still
undeployed at 29986+ (deploy retry offsets fixed +-6/8 orbiting
a refusing cell, spent frozen 26k, credits 5706 idle) -- a whole
seat lost to deploy stall, the same credits-pile/low-spent
pattern on PowdrKeg (seat spent 15424, credits 15432) and
Roulette. Yuri seat: harvesters read 0 through frame 15000
(deployed Slave Miner not in standing count) with 5 refineries,
veh 3 -- vehicle queue head blocked by Slave Miner queueing.
Baselines: Death7 all defeated 30477, PowdrKeg1 24174,
Roulette1 19188.

Ablations (all Death1 unless noted, honest): Yuri harvester
want 0 -> 27858 (veh 3/5 by 6015/9015 but refineries stuck 1,
seat spent 16366); Yuri want 2 + armor-first + war2-before-
radar + queue6 -> 32203; minus war2 -> 24710; minus Yuri ->
29885; minus queue6 (deploy escalation only) -> 30313.
Attack threshold 18->24: Death1 36687, Death7 28106,
PowdrKeg ~20042, Roulette 21095 (mixed, reverted). Reserve
32->40: 30276 (reverted). Normal both_jobs: 32771, ops_max
494212 near the 500k hard cap (reverted). Crisis-dest
deployable() 5x5 passable/height filter: ops blowout, two
seats stopped over budget at 19801/24016 (reverted; dest
126,127 was deployable terrain -- escort blocking, not ground).
Scatter ring 18 + deploy delay 60: 32047 (reverted).

Kept (wasm 5d7ff0cb): deploy retry search radius escalates
6 -> 42 cells every six retry moves (8 directions). Death1
30313 vs baseline 40340 (worse, honest -- baseline cell is a
lucky outlier; every variant landed 24-37k), Death7 31507 vs
30477 (better), PowdrKeg 24174 item-identical, Roulette 18929
vs 19188. Allied seat now deploys and re-relocates instead of
stalling 15000 frames. amazon seed1/7/13 item-identical to
air-line baseline (27/81366, 25/74400, 23/77817); 1v1 Brutal
alive 40000 buildings8 spent49926 item-identical; audit zero,
stopped=no, ops_max <=436863 (4v4) / <=302960 (amazon/1v1);
default-off flat120 crossing 84/4/112 final_hash
cd280674714a981d, ironmarshal_sim=0. No 4v4 win yet: early
relocation churn + Brutal income remain the measured gap;
next lever is crisis-relocation frequency/destination quality
without ops blowout, not production parameters (all ablated
worse or mixed).

## Crisis relocation quality (2026-12-27)

Diagnosis (Death seed1 4v4 vs Brutal, wasm 5d7ff0cb, all
defeated 30313): every seat relocated by 14626 and again
4500-6000 frames later (cap 2 exhausted by ~20k, economy
churn); air gate hypersensitive (seat3 packed at air 34 vs
AA 16 with ground defense 115; Roulette all four seats packed
~9.5k on air 48). Credits piled 12k at death.

Kept (wasm b3d68485): air-crisis gate air_power >= 52 and
1.5x AA (was 32 / 1.2x); second-relocation cooldown 9000
frames after arrival unless doomed gate / yard HP < 50.
Ablations: ground ratio 1.2->1.5 hurt (Death1 33114 vs
43761 at 1.2, reverted); air 48: Death1 43761 / Death7
41459 / PowdrKeg 27386 / Roulette 16884; air 64: Roulette
34025 but Death1 33910 with a seat stopped over ops; air 56:
Death1 44459 but seat stopped; air 52 kept.

Acceptance (4v4 vs Brutal, all defeated, no win yet):
Death1 30313 -> 45391, Death7 31507 -> 42588, PowdrKeg1
24174 -> 26818, Roulette1 18929 -> 34025. amazon
normal,normal 40000: seed1 20/58043 item-identical to base,
seed7 11/55785 (base 10/55895), seed13 4/60306 (base
5/55992). 1v1 amazon hard,hard: base defeated spent 20200,
kept alive buildings 14 spent 58239. audit zero,
stopped=no in kept cells; ops_max <= 460155 (Death1, over
the 450k soft cap, under 500k hard; longer-lived seats).
Default-off flat120 crossing 84/4/112 final_hash
cd280674714a981d, ironmarshal_sim=0.

## Destination scoring + ops throttle + bot label (2026-12-27)

UI (Logan playtest screenshot): skirmish dropdown showed
"机器人 · IronMarshal 鏂版墜/鏍囧噯/涓撳" -- the zh-CN/zh-TW
BotTier values in the ini files were literal mojibake
(double-encoded when added; BotChoice itself was fine, font
was fine). Fixed to 新手/标准/专家 (zh-TW 新手/標準/專家)
and BotChoice is now "Bot: {name}" (en/zh-CN/zh-TW) per
Logan's request.

Bot: crisis destination scoring deferred until the verdict
orders a relocation (crisis_dest = eight find pages, was paid
on every crisis eval with enemy power >= 32; outcome
unchanged, fallback guarantees a destination when the peak
is known); ore-density term added to destination score
(sampled ore cells within 12 cells, capped 20). Ablations:
density weight 300 hurt Death1 (45391 -> 39328, reverted);
weight 30 item-identical on all cells; full-sample density
loop spiked ops_max to 484946 on Death7 (wasm fuel), so
density is two-pass (top-8 base candidates only, early
break at 20). Playbook rotation budget-gated
(budget_left > 200k; 120k/200k/350k all outcome-identical
on Death7, spike was the density loop, not playbook).

Acceptance (wasm 67479031, 4v4 vs Brutal, all defeated, no
win yet): Death1 45391 item-identical, ops_max 460155 ->
433796; Death7 42588 identical, ops_max <= 402727;
PowdrKeg 26818 identical ops <= 345450; Roulette 34025
identical ops <= 428576. amazon normal,normal 40000:
seed1 27/81366, seed7 25/74400, seed13 23/77817 (alive,
item-identical to air-line baseline). audit zero,
stopped=no everywhere. Default-off flat120 crossing
84/4/112 final_hash cd280674714a981d, ironmarshal_sim=0.

## Opening playbook (2026-12-27)

Scout dog/brute (one unit, 3 legs toward nearest start /
perpendicular offset / home, enemy-contact early return,
excluded from army collection while scouting), crate pickup
(cell Overlay name lookup needed a host append-only fix:
rules_name_id/rules_id_name now answer NAME_OVERLAY; crates
are CRATE/WCRATE overlays, dispatch nearest spare within
18 cells, cap 8), neutral capture (oil>machine>hospital>
airport priority, bridge huts stay with bridge doctrine,
engineer must be on-map -- owned() matched the factory-held
queued engineer and capture was refused GONE; no escort
attack-move on the entry cell, it blocks the engineer;
captured read via Owner, Relation reads -9 after capture;
dispatch gated army>=22 after 4v4 ablation showed early
capture hurts team games), close-start branch (nearest
other start <=52: infantry cap +2, one early defense when
threat seen or frame>9000, engineer steal probe),
garrison probe (Command::Enter exists host-side; no
garrisonable candidate seen on amazon/Carville/Hills/
BayOPigs -- tech buildings space/cap 0 -- code gated,
0 triggers). Wall branch deferred (no wall slot).

Baseline note: task baseline amazon 27/81366, 25/74400,
23/77817 was air-line era; current main all-off ablation
reproduces 20/58043, 11/55785, 4/60306 and 4v4 Death1
45391 exactly, so comparisons below use all-off.

Ablation amazon seed1 vs all-off 20/58043: scout-only
23/66388, crate-only identical, neutral-only 23/60809,
close-only 21/66439. 4v4 Death1: all-on 39961, no-close
32226, no-scout 35482, no-neutral 46324 (one Brutal seat
defeated), all-off 45391 -- neutral capture was the 4v4
drag; army>=22 gate + opening budget gate 400k restored
it. Rejected: crate radius 25 (amazon seed7 defeated),
bridge-hut capture in opening (seed7 refinery loss /
stall), escort on entry cell, opening throttle 300
(4v4 38784), neutral cap1/dist32/prio>=4 (4v4 39598).

Acceptance (wasm 9f1cd5f8): amazon normal,normal 40000
seed1 alive 14/57840 (all-off 20/58043, buildings worse,
spent same), seed7 alive 23/80405 crate 8 dispatch/7
taken (all-off 11/55785), seed13 alive 20/64862 crate
1/1 (all-off 4/60306); scout orders/reached 4/3 all
seeds, close=1 nearest_start 33-34, garrison/steal 0.
Neutral capture proven BayOPigs oil dispatch 1456
captured 2056, Carville/Death captures 1-2 per seat.
4v4 Death1 vs Brutal all defeated 45960 (baseline
45391, +569), stopped=no, audit zero, ops_max <=489388
(seat1 near 500k hard cap -- watch). Default-off flat120
crossing 84/4/112 final_hash cd280674714a981d,
ironmarshal_sim=0. No 4v4 win yet.

## Ops throttle + seed1 money pile (2026-12-27)

Baseline reproduced exactly (wasm 206dadb8): amazon
normal,normal no watchers seed1 alive 14/57840 credits 7149,
seed7 23/80405, seed13 20/64862; 4v4 Death1 vs Brutal
(watchers 1, bot normal x4 / Brutal hard x4) all defeated
45960, ops_max 489388 seat1, audit zero.

Diagnosis seed1 money: late relocation churn (relocate at
30871, arrived 35386), army 9 / money 9471 at 36015,
crisis-rebuild queue attempts alternate war-factory/AA
every build visit (same-slot throttle never fires,
Factory_*_Queued reads 0 in production), normal build
starved behind rebuild. Spend rate is production-bound;
credits pile is an end-state, not a queue-depth problem.

Ablations (all worse, reverted): rich parallel defense +
deep vehicle queue + neutral-scan 450 cadence + ally budget
gate: 4v4 29838-31209; money-only 42382; rebuild global
450 throttle alone 43054, seed1 credits 7699; late rich
defense (frame>30000, money>=8000) never fired behind
crisis rebuild, moved ahead: seed1 buildings 13 credits
8376; playbook rotation 3->6: seed1 23/71173 credits 4
but seed7 defeated, 4v4 36598 ops_max 475298; playbook
budget gate 300k/340k: 4v4 39956 ops_max 401980.

Kept: budget gates only -- bridge/congestion/naval and
superweapon 250k->300k remaining, playbook 200k->280k.
Acceptance (wasm fdad122c): amazon seed1/7/13 item-
identical to baseline (14/57840 credits 7149, 23/80405,
20/64862), 4v4 Death1 45960 item-identical survival,
ops_max 489388 -> 471593 (still over 450k soft cap,
under 500k hard; gate 300k crosses the cliff to 39956),
audit zero, stopped=no. Money pile not fixed: every
spend-side change ablated worse on 4v4 or seed1; root is
relocation churn + production-bound spend, next lever is
relocation frequency, not queues.

## Bot module split (2026-12-27, pure refactor)

lib.rs (6102 lines) split into state.rs 1158 / economy.rs
1696 / opening.rs 489 / strategy.rs 759 / tactics.rs 1442 /
crisis.rs 559, lib.rs 39 (module declarations, glob
re-exports, SDK entry macros); decision.rs unchanged pure
core. Code moved verbatim in original order, only
pub(crate) visibility added. Acceptance (wasm 8e07591e):
amazon normal,normal 40000 seed1 alive 14/57840 credits
7149, seed7 23/80405, seed13 20/64862 -- item-identical
to ops-money baseline; 4v4 Death1 vs Brutal all defeated
45960 identical, ops_max 475260 (baseline 471593, wasm
layout only), audit zero, stopped=no; default-off flat120
crossing 84/4/112 final_hash cd280674714a981d,
ironmarshal_sim=0. cargo check wasm32 passed.

## 2026-12-27 转移频率治理 + 试玩问题修复（feature/relocation-frequency）

基线（main d6cc5cba6a，含 bot 拆分）：4v4 冷酷 Death seed1 全灭 45960，ops_max 475260，audit 全零；Death7 42588、PowdrKeg1 26818、Roulette1 34025。

诊断：Death1 四席转移并非连环失控——seat5 两次（16096 空军门边缘、24391 二转）、seat4/3/2 各一次；触发时防御常与敌相当甚至更强（seat2 enemy117/air84/defense160），表面像守得住却跑。八组转移消融全部不优于基线：二转冷却 14000→39890、地面 stand-fast→42453（ops 498533）、空军门 2 倍 AA→37452、地面比更早转移→40274、二转仅 doomed→37851、转移后停攻 6000→45960 中性、目的地 ally 加分清零（连带冷却清零）→43814、冷却 6000→45960 中性。结论：转移阈值已在局部最优附近，盲调有害；真杠杆是转移后恢复、MCV 展开成功率、经济吞吐与兵种火力。

试玩问题根源与修复：
- MCV 展开重试卡死（tries 219/291/327）：deploy 移动重试只等固定 240 帧就下展开令，MCV 未走完被打断停在坏地面反复 refused；护卫散开要求 RELOCATIONS>0，非危机 MCV 被自家单位堵 footprint 不散开。修复：等待改为 radius*50 帧，散开去掉转移条件并含矿车/工程师；expansion 展开重试等待 300→600。
- 巡线只有一部分兵执行：collect_army 缓冲与单条 order 均为 64，超额单位（多为步兵尾部）永不被收集。修复：缓冲 96（128 版 Death7 有席 ops 超预算停机，弃），attack-move 按 32 分批下令（defend/双路/波次/护卫）。
- 屯兵矿区、idle 傻站：无 rally，生产单位停工厂出口/idle 不索敌。修复 idle_regroup：frame>6000 每 900 帧，home 35 格内 idle 单位敌在脚下 attack-move 自身格索敌，否则向避矿 rally 环集结；排除 retreating/hero/scout/harass/dual/ambush。fix1 版开局即搬单位 Death1 39184，收紧后恢复。
- 后期不动/多重工少兵：train 队列 cap 固定 5 不随重工增加，rich_spend 在 vehicle_core 满时停产。修复 queue_cap 随重工 +2/座（上限 +6），rich_spend 扩为 money>=8000 且 army<64 也续产。
- 防守不会守：电力余量 cap 150，盟军建造序列电厂只到 3，光棱塔多时打掉一两个电厂即停电。修复 margin cap 300、电厂上限 8、盟军序列加 POWER 4、电厂放置间距惩罚三倍分散。家里坦克少：波次 reserve 原为收集尾部（步兵），车辆全出门；改为均匀抽取 reserve，车辆留家。盟友援军零星送：aid 上限 8→12 且 aid<6 且威胁<12 不出（集结再上）。分基地裸奔：place() 全部锚主基地，分基地无电/防/产；改为分基地缺 POWER1/DEFENSE2/WAR1/BARRACKS1 时锚分基地放置，候选搜索中心随锚点。
- 基地太多/两基地挨一起/花钱造基地：扩张 MCV 上限 yards<3 无地图区分。修复建造场上限按地图跨度：MAP_SPAN>=180 最多 3，否则 2；省下的钱进兵。扩张展开后必须跟进建造（上条 place 锚点）。兵线添油：波次 reserve 均匀抽取 + idle 集结 + aid 集结门槛，成波不添油（见 AI-DESIGN 原则）。
- 苏军整体拉/不修桥/后期火力：诊断为苏军 support V3 比例 1/6、Apoc 钱门槛 2000（钱常钉近 0）、桥修工程师门槛 money>=6000/army>=18、桥修距离 40 格、重试锁 2700。试改（support 1/4、Apoc 1200、工程师 3000/14、距离 64、锁 900）与 ops 节流合并的 fix3 版 Death1 46399 但一席 ops 停机、Death7 36559，整体变差，已回退；苏军/桥修单项消融留待下一轮，不盲改。
- 堵车与寻路开关：铁帅寻路增强默认关（Logan 拍板），未勾选时是上游 VERA20K 寻路；Game Options 第一页“VERA20K 寻路”是上游改进 vs 原版，翻页“铁帅寻路增强”才是 adaptive+faction 叠加层，两者可同勾。试玩堵桥先确认开关已勾。

结果（fix2，缓冲128）：Death1 55196（基线 45960）、PowdrKeg1 26913、Roulette1 34950、amazon seed1/7/13 建筑 19/25/14；但 Death7 39451 且一席 ops 超预算停机。fix4（缓冲96+idle budget400k）：Death1 46451、Death7 34874，ops_max<=449584 无停机。fix5（关 idle）：Death1 36080、Death7 36952，idle 集结净有益。fix6（fix4+防守全包：电力300/盟军电厂4/分基地锚点/reserve均匀/基地上限/援军集结）Death1 35301、Death7 36478 全面变差，已拆包：电力余量降至200保留、电厂分散保留、基地上限与援军集结保留，分基地锚点与 reserve 均匀抽取回退（原则记 AI-DESIGN，实现待更温和版本）。fix7（36745/30864）仍差，继续拆至 fix8=fix4+建造场上限：Death1 46451、Death7 34874 与 fix4 逐项相同（上限在 Death 未触发），ops_max<=449584，audit 全零。防守全包原则记 AI-DESIGN，温和实现待下一轮单项消融。仍未 4v4 赢冷酷，部分席 credits 仍堆，经济吞吐是下一杠杆。
- 巡线坦克停下扭动：地面巡线是长距离 Move，恰是 interface hold（move_only 长途分批）执法范围——相位内让行方向的前进步被 `interface_hold_blocks` 拒绝，横向/后退步仍允许，于是停下左右扭动，相位翻转后继续；convoy yield 同理。开关关时咱们执法全关，扭动只可能来自上游寻路或 bot 重下令；开关开且长途巡线出现停-扭-继续是设计内的分批等待，不是 VERA 与铁帅冲突。判别法：同一巡线关开关复现则上游，开开关才出现则 interface hold。后续可给巡线/玩家显式命令豁免 hold（玩家命令优先原则），待拍板。
- 中文调试日志：状态行每 3000 帧输出中文（阵营/模式/钱/兵力/建造场/转移次数/展开重试/波次），节流不刷屏，ops 仅复用已有计数。

恢复收口复验（2026-12-28，提交 d9d8bbed22 已推，wasm sha256 1cf91bca）：amazon seed1 watchers=1 normal,normal 40000 存活 buildings=19 spent=59825 audit全零 ops_max=278436；4v4 Death seed1 watchers=1 全灭 46451（基线45960）audit全零 ops_max=373771；flat120 crossing 默认关 arrived84 dead4 final_stuck112 final_hash=cd280674714a981d ironmarshal_sim=0。实际保留=fix8（缓冲96+32分批、idle集结、队列随重工、建造场上限、展开等待/散开、中文日志）；电力余量/reserve均匀/援军集结/分基地锚点全包变差未保留，记遗留。

## Defense/power/aid + playtest round 2026-12-28 (feature/defense-power)

Diagnosis: wave reserve was the collect-order tail (infantry), every
tank was sent; expansion yard got no power/defense (global counts +
home anchor); shipyard water check counted 8 float cells (bridge
pocket trapped the fleet); bridge repair blocked by Defend mode,
4500 lockout, 40-cell radius, one 16-object page; harvesters sent
to ore by the remembered enemy base; idle regroup every 900 frames;
MCV deploy scatter delayed first attempts; scout stopped at 9000
frames / 3 legs / 1 unit; amazon seed7 refineries lost, money 2, a
queued building stalled paying and blocked the refinery rebuild for
30000 frames (disadvantage loop).

Kept: reserve partition (vehicles stay home), expansion anchor
power+2 defenses placed at neediest yard, shipyard open-water proxy
(>=24 float cells, >=8 beyond 20 cells), bridge repair low-risk
gate (enemy deck <3, threat <6, blow lockout 1800, radius 60, 4
pages), harvester ore enemy-intel penalty, idle engage cadence 300
(rally still 900) radius 45, MCV deploy scatter later + faster ring
escalation, scout 18000 frames / 6 legs / 2 units, sell
non-essentials to break the no-refinery money stall, micro ops gate
(budget_left <= 350k skips micro; a seat stopped at 24031 on ops
before this).

Ablated and reverted (Death1): defense-aware power margin +
dispersion (37685 alone), early home response (39124 alone), ally
aid staging rally (arrived 0/N, 35196), proximity aid selection
(37545), full package (42098). Reserve alone 44014/38121 vs
baseline 46451/34874.

Acceptance (wasm 3185b883): Death1 4v4 vs brutal 49037 (baseline
46451), Death7 28462 (baseline 34874, worse, recorded), amazon
seed1 28 buildings spent 82124, seed7 25/78423 (was 7/20998 stall),
seed13 19/75799, all survive 40000; audit zero, stopped=no,
ops_max <= 433095; flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0. 4v4 vs brutal still not won.

## Stage 2+3 shipyard/bridge/disadvantage/intel/scout (2026-12-28, feature/defense-power)

Baseline trigger audit (stage1 wasm 3185b883): shipyard/naval
sortie 0 on amazon, BayOPigs and Carville -- the money gates
(shipyard 5000, naval 4000) never align because credits pin near
zero once production runs. Bridge repair fired 5 (BayOPigs),
5 (Carville), 12 (Death1 4v4). Opening scout orders/reached
14/6 amazon and Death seats, 14/2 BayOPigs, 14/4 Carville.

Kept, single-item ablated:
- Naval chain late gate: shipyard frame>=28500 + money>=1000
  (was money>=5000, no frame gate), naval money>=1500 (was
  4000), capital >=2500, one naval queue per visit with fleet
  cap counting capital ships (same-visit queue overshot to 6
  destroyers). Early variants ablated worse: shipyard at ~13000
  amazon 28->22 buildings, BayOPigs lost its expansion yard;
  frame>=24000 Death1 43206 (naval diverted a crisis seat);
  frame>=33000 Death1 49205 but BayOPigs sortie 0 by 40000.
  At 28500: amazon1 shipyard+2 sorties (ships 3->4, from 73,56
  toward intel), BayOPigs shipyard+1 sortie, Death1 49757.
- Shipyard placement scores candidates by distance to far
  float cells (>20 from yard), so the yard lands by open water
  not a bridge pocket; no open-water proof (WATER_NEAR<8) means
  no naval production. BayOPigs buildings 26->27 in that step.
- Crisis rebuild single-deep (disadvantage-loop root): the
  rebuild alternated power/refinery/barracks queue orders every
  visit (same-slot throttle fell through to the next slot, rich
  two-deep queue), switching/resetting building production --
  Death1 seat3 logged 62 refinery + 52 barracks + 16 power
  queue orders with ~9600 credits idle and pow/bar/ref/war all
  0 for 3000+ frames. Now busy queue or same-slot throttle
  waits; priority power -> refinery -> AA -> barracks -> war,
  window 12000->18000 frames (deploy eats ~3000). Rebuild queue
  logs 15 total on Death1; seat3 recovered to pow2/ref2/bar1/
  war1 by 36015 in the isolated run.
- No escort, no pack-up: army<8 and yard not doomed / HP>=50
  does not relocate (MCV would die unescorted); doomed yard
  still packs. Deploy deadline: escort scatter twice as often
  past 12 deploy tries. Both neutral on Death1 (49757, no-pack
  0 triggers -- guard for the playtest case).
- Intel decay: harvester ore penalties (intel cell / enemy
  peak) full for 9000 frames then linear to zero at 18000
  (intel penalty previously never expired); naval sortie only
  targets intel/peak younger than 18000; ENEMY_PEAK_FRAME
  tracked. Neutral item-identical on amazon1/BayOPigs.

Ablated and reverted: bridge-hut-only repair (BayOPigs repair
5->0, spent 76634->68828, no sortie), tech-only repair
(BayOPigs 24 buildings, expansion lost), refinery-preferred
stable intel cell (amazon 26->21 buildings), fast intel decay
10800 horizon and peak-age-keyed ore penalty (amazon 21
buildings / 68600 spent), mid-game dog rescout on stale intel
(triggered 1x per map but amazon sortie 2->0, BayOPigs
shipyard 1->0, buildings_lost 5). Bridge repair therefore
keeps capturing any neutral building: the early tech captures
pay for the engineer, and repair trigger rate is healthy.

Acceptance (wasm 760f60d6): amazon seed1 alive 26 buildings
spent 78671 (stage1 28/82124), seed7 alive 23/78219 (25/78423),
BayOPigs seed1 alive 28/78574 (baseline 28/78967) shipyard 1
sortie 1 bridge repairs 5 scout 14/2; Death1 4v4 vs brutal
49757 (stage1 49037), bridge repairs 12, scout orders 28,
relocations 5, rebuild queues 15, audit zero, stopped=no,
ops_max<=433158; flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0. Still no 4v4 win.

## Stage 4+5 wave odds / defend-light / Soviet gates (2026-12-28, feature/defense-power)

Diagnosis: amazon1/7 and Death1 combined lines show Soviet
support 0 and veh2 (Apoc) 0 all match, AA standing 8 (want <= 4,
pipeline not counted), main veh 0-7, infantry 16+6, one wave in
40000 frames on amazon -- money gates (V3 1200, Apoc 2000) never
align with credits pinned near zero, and the deep vehicle queue
locks composition picks. Wave launch had no local-odds read;
defend recalled the whole map for light probes.

Kept, single-item ablated (Death1 4v4 vs brutal, baseline 49757):
- Wave local odds: visible enemy combat + defense buildings
  (x2) within 25 cells of the target vs send-force power; hold
  ~900 frames only on a near-2x local overmatch (send >= 36
  always goes). Tighter 1.1x/retarget band 47839, reverted;
  1.8x hold 52379 (held 5x).
- Defend-light advantage read: below heavy recall (threat < 8,
  power_near < 64) distant (>45 cells) units are not recalled;
  home force answers the probe. 52379 -> 53815.
- Soviet V3 gate money 1200 -> 0, main floor 8 -> 6; Apoc gate
  2000 -> 0 (lab + ratio kept). Neutral item-identical on
  amazon1/Death1 alone (queue admission is the binding
  constraint), kept as the diagnosed gate fix.

Ablated and reverted: AA queue throttle 1/1350 frames (amazon
waves 1 -> 4, support 4, but Death1 35618 -- brutal air needs
the AA pipeline); queue_cap 5 -> 3 (amazon spent 78671 ->
104200, buildings 31, waves 3, Death1 42431) and 5 -> 4
(Death1 40271) -- crisis seats need the deep queue; idle
peak-chase (Death1 43017, waves 0); harvester flee home
(45600, 30 flees); support/AA-first wave partition (45119);
rich_spend 6000/8000 -> 4000/6000 and Kirov refineries 3 -> 2
(both neutral item-identical, reverted).

Acceptance (wasm f97b672b): amazon seed1 alive 26 buildings
spent 78671, seed7 alive 23/77484 (stage3 23/78219); Death1
4v4 vs brutal 53815 (stage3 49757, +4058), wave held 9x,
audit zero, stopped=no, ops_max <= 431173; flat120 default-off
final_hash cd280674714a981d ironmarshal_sim=0. Still no 4v4 win.

## Stage 6 patrol hold exemption (2026-12-28, feature/defense-power)

Patrol stop-twist-resume root cause: a long player Move/Patrol is
inside the interface batch hold's scope (preset trip 48, gate 0), so
in the yielding phase its advancing step is refused while lateral /
backward steps stay legal -- the tank stops, twists, then continues
at the phase flip, even with no opposing column to batch against.

Fix (player intent outranks traffic batching, same semantics as
convoy owner-order cancellation): the per-house congestion view of
an active human player's house (`owner_is_human` and not
multiplay-passive) is marked `interface_hold_exempt`;
`interface_hold_blocks` and `interface_hold_waiting` both stand
down for that view. Computer/bot houses keep the hold, so AI mass
columns still batch. Bench crossing/march houses are passive
harness houses, so they keep the hold and the matrix is unchanged
by construction. Trade-off recorded: human-vs-human mass crossings
lose batching (upstream behaviour) -- accepted, humans manage
their own columns. AI held-column lateral shuffle is unchanged
(small-column re-path shuffle measured helpful; not touched).

Opt-in semantics changed, so the compatibility fingerprint version
bumped `ironmarshal-sim-v2` -> `ironmarshal-sim-v3`; preset
fingerprint now `5ec4f0697d0bbcd9`. Default-off identity stays 0.

Matrix spot check (3600 tick, seed 0x5EED0001, arrivals/dead/stuck
and waiting item-identical to VALIDATION-2026-12-26-FINAL; opt-in
final_hash differs only via the v3 fingerprint fold):

| cell | result | waiting |
|---|---|---|
| flat120 off | 84/4/112, hash `cd280674714a981d`, sim=0 | 8874 |
| flat120 adaptive | 135/11/54 | 8910 |
| flat120 adaptive+faction | 106/6/88 | 7935 |
| Potomac allied adaptive+faction | 74/0/26 | 1764 |
| BayOPigs allied adaptive+faction | 99/0/1 | 5757 |
| Death march400 adaptive+faction | - | 10987 |
| Death march2000 adaptive+faction | - | 318122 |

Unit tests: `player_house_view_is_exempt_from_interface_hold`
(blocks+waiting stand down, rebuild marks only the exempt house,
global field never exempts) plus ironmarshal fingerprint/preset
and owner-order tests, 6 passed (`--lib` scope; doctest step hits
the known rustdoc symlink WinError 448 in the SSH session).

## Stage 7 final test + deploy smoke (2026-12-28, feature/defense-power)

Setup: sim-bench skirmish, watchers 1, bot seat 1 (1v1) /
seats 1-4 (4v4), bot tier normal. 1v1 amazon seed1 computers 2
ticks 40000, difficulty `normal,hard` (Brutal) or `normal,vera`
(VERA AI commander seat); Soviet is the default country
(Russians), Yuri `--countries Yuri,Russia`, Allied
`--countries America,Russia`. 4v4 Death computers 8, teams
1,1,1,1,2,2,2,2, difficulty normal x4 / hard x4, ticks 60000.
Wasm `f97b672b` (stage4+5 bot, unchanged by stage6), exe built
2026-12-28 05:10 (stage6 code, before the 05:12 docs commit).

| cell | result | buildings | spent | units_lost/buildings_lost | audit | ops_max | stopped |
|---|---|---|---|---|---|---|---|
| amazon seed1 Soviet (default) vs Brutal, 40000 | defeated 35920 | 0 | 24285 | 47/6 | 0 | 219156 | no |
| amazon seed1 Yuri (`Yuri,Russia`) vs Brutal, 40000 | alive 40000 | 5 | 62738 | 65/7 | 0 | 329498 | no |
| amazon seed1 Allied (`America,Russia`) vs Brutal, 40000 | defeated 26905 | 0 | 32016 | 57/13 | 0 | 227233 | no |
| amazon seed1 Soviet vs VERA AI, 40000 | defeated 19599 | 0 | 18837 | 35/5 | 0 | 204393 | no |
| Death seed1 4v4 vs Brutal, 60000 | all defeated, last 53815 | 0/seat | 28622/105469/57315/61476 | 57/141/93/106, 12/27/11/12 | 0 | 431173 | no |
| Death seed7 4v4 vs Brutal, 60000 | all defeated, last 33404 | 0/seat | 20453/52601/56582/30601 | 38/99/78/68, 8/14/13/4 | 0 | 312675 | no |

Enemy lines: Soviet cell Brutal buildings 38 spent 109728
lost 31/0; Yuri cell 36/105414/35/0; Allied cell
31/75730/38/0; VERA cell buildings 30 spent 87592 lost 14/0.
Death seed1 last-seat 53815 reproduces the stage4+5 baseline
exactly; seed7 33404. Audit zero and stopped=no in every cell,
ops_max <= 431173 (under the 450k soft cap).

Honest result: still no 4v4 win vs Brutal on either seed.
1v1 vs Brutal only Yuri survived to 40000 (5 buildings);
Soviet defeated 35920 and Allied 26905 -- Soviet 1v1 Brutal
was alive 40000 buildings 8 spent 49926 in the team-play era,
so the overnight stages traded single-seat Brutal survival for
4v4/normal gains; recorded, not tuned in this stage. 1v1 vs
VERA AI defeated 19599.

Deploy smoke (game not running): wasm sha256
`f97b672b6430df2a5d82a4b513a1c431dadd81f8f009c2c0dc7a806f38f4ad2e`
identical in bots target, repo `Bots/`, and fast `Bots/`;
`vera20k.exe` sha256
`994e2d882e98beb59c6cbacd12f94025d0aab350a5bc3f111d427595f4e67d03`,
`sim-bench.exe` sha256
`d9a9dcc0027089da0a43faaafa705d7d3efb8b28ab0803d259cc3c16c7c13fd1`.
Smoke amazon seed1 normal,normal 3000 ticks: ticks=3000,
bot buildings 4 spent 4806, audit zero, stopped=no,
ops_max 149255. Playtest shortcut points at fast `vera20k.exe`.

## Soviet/Allied 1v1 Brutal survival (2026-12-28, feature/soviet-allied-survival)

Baseline reproduced: Soviet defeated 35920 (refineries 0 by 12016,
vehicle queue 13, money pinned 1, sell breaker ate radar/barracks/
power), Allied defeated 26905 (base wiped 15016-17058, credits
10143 unspent, crisis enemy_power read 0), Yuri alive 40000,
Death1 4v4 last 53815.

Ablations (all reverted): no-refinery train pause Soviet 24181;
reserve 45 identical; attack threshold 28 Soviet 21240; AA cap /
main-core gate identical; infantry cap 6 Soviet 17904 / Allied
18972; Allied depot/refinery earlier identical; Soviet refinery3
earlier 24622; crisis ratio 1.0 identical (never triggered);
queue cap 3 Soviet 29614 / Allied 24342; harvester priority
Soviet 15622 / Allied 18790; building ToggleRepair Soviet 24181
(Allied identical, money gate); sell-breaker off Soviet 27781;
threat units 2 Soviet 22292 / Allied 20177; Allied support gate
identical; Allied defense4 18290; Allied lab earlier 22897.
Playtest package (scout reissue, crate radius 30, neutral army
16/frame 36000, bridge on-map engineer, shipyard water 40/16,
rally anti-refinery) made Soviet alive but Death1 36207 and
Yuri 32748 -- reverted; rally anti-refinery alone Allied
26905 -> 20154-20935, reverted and recorded as scheduling.

Kept (one line): Soviet engineer queue gate money 3000 / army 14
(other sides keep 6000/18; all-sides early killed Allied 14934).
Acceptance wasm 315e6793: 1v1 Brutal amazon seed1 Soviet alive
40000 buildings18 spent65750, Allied defeated 26905 (unchanged,
target missed), Yuri alive 40000 buildings5 spent62738;
4v4 Death seed1 ticks 60000 (seats 3/4 defeated 35845/34046,
seat1 limbo buildings0/objects0 not defeated -- not a win),
seed7 all defeated 38270 (baseline 33404); amazon normal seeds
1/7/13 alive buildings25/27/24 spent76770/83073/72070.
Audit zero, stopped=no, ops_max <=387387.

## Allied crisis perception (2026-12-28, feature/allied-crisis)

Diagnosis (probe counters/logs, amazon seed1 Allied vs Brutal,
baseline defeated 26905, credits 10143 unspent): enemy_power
reading 0 at the 3000-frame log cadence was not a scan bug --
scan truncation never fired (<= 30 visible enemy objects, cap
128), but visible-enemy power gives no early warning: contact
appears at 6-17 cells (sight radius), so the 45-cell ring reads
0 until the base is under fire, and enemy intel memory was
never established all match (INTEL_FRAME never set, peak age
grew to thousands between contacts). Cost-based power misreads
both ways: 19 conscripts read enemy_power 19 (below the 32
eval gate, threat 19) while removing 104 building HP-percent
and a building in 600 frames (12315-12915); then 3 Apocs read
44-59 against a cost-inflated defense of 133-147 (infantry/AA
counted at full cost against armor, army engaged elsewhere),
so every ratio gate held and the yard died ~17000 at yard_hp
100 in the last probe sample. After yard loss the seat is a
zombie (deploy fallback refused, credits pile).

Kept: Allied-only building-damage crisis channel. Yard-local
(<= 30 cells) building HP sampled every 150 frames; cumulative
damage (missing-HP growth + 100 per building lost) in an
8-slot ring gives a 900-frame loss rate; loss >= 80 with an
enemy present (power >= 12 or threat >= 4) relocates
regardless of the cost-power ratio and bypasses the
9000-frame second-relocation cooldown. Counter proof: damage
triggers 2 (relocate 12765 dest 107,64 after infantry damage
loss900 148; relocate2 21615 loss900 106 bypassing cooldown,
dest 80,22), MCV arrived both times, spent 32016 -> 46838,
credits left 10143 -> 3847, defeated 26905 -> 27053. Target
missed: still no Allied 40000 survival -- the relocated army
(Grizzly/IFV/GI, lab never stands, veh2/support/air 0) loses
the trade to Apoc/Rhino mass (enemy power total 172 by
26700). Crisis destination also gains Placeable-anchor
validation with counters (0 validated / 2 unvalidated on this
cell: far destinations are unseen ground, fallback kept).

Ablated and reverted: damage gate on all sides (Soviet alive
40000 -> defeated 22254, Yuri alive -> 30580 deploy-stalled;
hence Allied-only, sampler/probe also Allied-only so Soviet/
Yuri/amazon-normal reproduce baseline item-identical);
global (non-yard-local) damage scope 28642 but loss900 pinned
by the abandoned old base and second relocation fired back
west -- local scope kept for correctness over the chaotic
single-cell gain; power>=32 defend recall 22013; destination
range cap 45 cells 19024 (dest 7,84 deploy-stall); damage
threshold 50 identical (loss jumps 48 -> 148 between
samples); Allied crisis-rebuild radar+lab neutral (spent
+200, same death; rebuild list never reaches them).

Acceptance (wasm 591e0384): 1v1 Brutal amazon seed1 Allied
defeated 27053 (baseline 26905, target missed), Soviet alive
40000 buildings18 spent65750 and Yuri alive 40000 buildings5
spent62738 (both baseline-identical); amazon normal seeds
1/7/13 alive buildings25/27/24 spent76770/83073/72070
(baseline-identical); 4v4 Death seed1 ticks60000 seat1 limbo
buildings0/objects0 not defeated (baseline same, not a win),
seats defeated 31054/36819/37484, seed7 all defeated 37521
(baseline 38270, -749); audit zero, stopped=no, ops_max
<= 387744; flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.

## 2026-12-28 congestion-negotiation (Logan playtest package)

Feedback: ore/refinery blocking and ally negotiation, two-base
redundancy, defense scaling by safety, AA troops over AA guns,
bridge-repair extremes, navy unused, waves arriving piecemeal,
rally points on bridges/ore/doors, GI deployment, support units
face-tanking, MCV packing then standing still, traffic jams.

Diagnosis/ablation (amazon 1v1 brutal seed1, Death 4v4):
- Full package: Sov alive b24, All 23219, Yur alive b14,
  Death1 all defeated 35329. Allied regressed from 27053.
- Wave staging disabled: identical (never fired, target within
  40 cells) -- removed, cohesion stays attack-move deathball.
- Ore-clear immediate regroup disabled: All 23990 -- the
  every-300-frame re-order churn hurt; removed.
- MCV move reissue throttle (150f) was the main culprit:
  restoring per-tick reissue All 23219 -> 31473.
- Rally avoid-scoring + support-back disabled: Yur alive again,
  Death7 25930 -> 37436; both removed.
- Bridge hut-only: Death1 34757 vs hut-priority two-pass
  60000 (neutral income is load-bearing); kept two-pass:
  CABHUT first, other neutrals second, intact-bridge skip,
  on-map engineer only, urgent repair (army>=18, cooldown
  450, mild Defend risk allowed).
- MCV unstick kept narrow: same cell 2700f, scatter only
  blockers within 3 cells.

Final (wasm aedf5b23): Sov alive b18 spent65750 (baseline),
All 27653 (baseline 27053), Yur alive b5 spent62738
(baseline), Death1 60000 limbo, Death7 31640 (baseline
37521, chaotic regression noted), amazon normal b24/27/24
spent 76770/83073/72070. audit all zero, stopped=no,
ops_max <= 427407.

## 2026-12-28 ally-negotiation (shared intent interface)

Host interface (append-only): house property
`IronMarshalAllyIntent`, packed `kind*1_000_000 + x*1000 + y`
(kind1 wave target, kind2 yard/rally cell, kind3 reserved
chokepoint; 0 clears). Bot writes only its own house
(allowlisted, format-validated, frame-stamped in ExtRuntime
like bot_help: not saved, not hashed, deterministic publish,
900f expiry, republished every 300f after load). Reads gated
in host: viewer must be mutually allied with the target house
(or itself); enemies and client/module readers get 0 -- team
voice, not intel. No sim state, fingerprint or audit change.

Bot: publish wave/yard intent every 300f, read ally intents,
rally regroup scoring yields within 10 cells of an ally yard
intent, joint-wave timing counted. Counters intent
pub/seen/yield/join logged every 3000f.

Ablation (Death 4v4 seed1): assist-wave ordering on ally
target 60000 -> 43475 all defeated (stripped home defense,
fed piecemeal) -- removed; negotiation informs, wave layer
keeps target choice. Publish/read/yield only: Death1 60000
two seats alive (C3 b12 spent149193, C2 b4; baseline limbo
b0), Death7 31640 baseline-identical. intent pub/seen
40/40 by tick12016; yield/join 0 in bench (regroup rarely
lands within 10 of ally yard on Death; mechanism live,
trigger unproven in bench, playtest counters will tell).

Final (wasm 03812e4e): Sov alive b18 spent65750, All 27653,
Yur alive b5 spent62738, amazon normal b24/27/24 spent
76770/83073/72070 -- all baseline-identical (1v1 inert, no
ally). audit all zero, stopped=no, ops_max <= 427404.

## 2026-12-28 base-region-aa + diagnostic overlay

Diagnosis (baseline wasm 03812e4e): expansion measured distance
only from the main yard, so amazon normal seed7 landed two
expansion yards ~14 cells apart (95,70 / 105,60); defense target
was a flat 2/4/8 with no safety input and the 8 never reached
(peaks Sov4/All2/Yur0); AA want was blind to queued production
(peaks 8 vs want 4), Yuri `aa_type 0` (`YGAT` does not resolve;
`YTNK` is itself the Gatling tank, `LTNK` the Lasher), and the
Yuri AA floor never queued behind the hoard cap.

Kept: (1) one base per area -- expansion ore pick, waypoint
fallback, offset deploy cell and deploy-retry ring must all sit
>= 24 cells from EVERY standing yard (crisis relocation exempt;
second ore candidate kept so the MCV never idles; a destination
later invaded by a landed yard is abandoned and re-picked).
Counters region rej/abandon/min_d2 (amz7: 83/1/689).
(2) Defense safety tiers -- frontier (threat/intel/power/houses
near) cap 8, contested 4, safe (9000f quiet + far intel) 2;
build order skips defense at cap, surplus defense inland turns
to war factories, frontier anchor target 3, tower placement
prefers frontier yards. Counters def_cap/skips/frontier.
(3) AA floor, weak form only -- want `(air/4+2).clamp(2,4)`
(old formula), floor queues bypass the hoard cap when due
(veh>=12 or air>=6 or aa<2), gun cap stays 2, skips counted.

Ablation (Sov/All/Yur brutal + amz7 normal, Death 4v4):
- Full first package (AA floor3/cap6 + pipeline accounting +
  gun cap1): Sov b23/67209, All 22232 (baseline 27653), Yur b5,
  amz7 b24 -- AA part harmful.
- AA off (region+defense): Sov b23/68850, All/Yur baseline-
  identical, amz7 b29/85542 (baseline b27/83073), Death1 60000
  two alive baseline-identical.
- AA-lite (floor2+pipeline+Yuri table LTNK/YTNK): All still
  22232, Yur b2, amz7 b21. Allied culprit was pipeline/cap:
  IFV capped at 2 (baseline peak 6, the anti-Rhino core).
- AA-lite2 (Allied floor4 + 1800f pipeline decay): All 21658,
  Yur spent 41271 collapse, amz7 b20. Worse.
- AA-lite3 (pipeline off, old want, bypass + gun cap1, Yuri
  table): Sov/All/amz7 = AA-off, Yur defeated 39798 -- the
  Yuri table change alone is harmful, reverted (YTNK Gatling
  mainline is the AA arm; YGAT left unresolved, noted in code).
- Gun cap1 alone: Death1 60000 two alive -> 43794 all defeated;
  conditional cap1 (AA troops>=4): Death1 49274, Death7 34036;
  bypass-off under conditional cap: Death1 identical 49274 --
  gun cap is the culprit, bypass innocent. Gun cap back to 2.
- Region off: amz7 b28/82669 vs final b29/85542 (region helps);
  defense-tier off: Sov b18/65750 baseline vs final b23/68850
  (tiers are the Soviet gain).

Final (wasm 1280c7ce, host exe 529cf6ab): Sov alive b23
spent68850, All defeated 27653 baseline-identical, Yur alive
b5 spent61855, amazon normal b24/29/24 spent76770/85542/72070,
Death1 60000 two seats alive (C2 b4 spent32430, C3 b12
spent149193, baseline-identical), Death7 34036 (baseline
31640). audit all zero, stopped=no, ops_max <= 409187;
flat120 default-off final_hash cd280674714a981d sim=0.

Diagnostic overlay (same branch): append-only house property
`IronMarshalDiag`, packed kind*1_000_000+x*1000+y (1 wave,
2 yard, 3 relocate, 4 expansion, 5 threat peak, 6 intel,
7 regroup/sector, 8 mode/army; 0 clears). Bot writes only its
own house (allowlisted, validated); markers live in
`ExtModules` pure state -- never serialized, never hashed,
900f expiry, republished every 300f (diag_pub 1016-1024 by
tick39016 in 1v1 bench). Wasm reads ally-gated like intent.
Overlay: I toggles, U cycles ONLY through houses currently
publishing markers (our bot seats), rings + yard arrows +
ASCII labels (WAVE/YARD/RELOC/EXPAND/THREAT/INTEL/REGROUP,
`IM h<house> <mode> A<army>`) on the foot-path channels;
GAME.FNT has no CJK, so labels are ASCII codes and the toggle
log carries the Chinese name. Default off, read-only; toggle/
cycle counters + seat log prove the switch; unit test
`ironmarshal_diag_overlay_toggles_and_cycles_only_publishing_seats`.
Left: Allied still defeated 27653, AA floor is the weak bypass
form (pipeline/cap/gun-cap all ablated harmful), Yuri YGAT and
aircraft `DISC` (suspected `DISK`) type names unresolved,
in-game overlay visual check by playtest.

## Allied lab round (2026-12-28, feature/allied-lab)
- Playtest deploy first: main ceef522c65 (PR #64 base-region-aa), exe 53294456, wasm 3881992e, amazon3000 smoke stopped=no audit zero.
- Diagnosis (1v1 brutal Allied amazon, defeated 27653): GATECH never stood at any status line; veh2/support 0 all match. Radar dies in first relocation (~13k), crisis rebuild list had no radar/lab, build-order war2 entry blocks lab, so Prism/Mirage unreachable.
- Ablations: lab before war2 22032 (reverted); prism/mirage money gates zero alone identical 27653 (lab absent); rebuild radar/lab after war2 identical (never reached); rebuild radar->lab before war2 29447 (radar restored ~19k, lab queued, still not standing at status lines); lab right after radar in build order 17938 (reverted).
- Kept: allied crisis rebuild radar->lab before war-factory target; allied prism gate 700->0, mirage money 1200->0, mirage main floor 8->6 (inert this cell, same lesson as Soviet gates).
- Acceptance wasm 098a2669: 1v1 brutal Soviet alive b23/68850, Allied defeated 29447 (baseline 27653, spent 57844), Yuri alive b5/61855; amazon normal b24/29/24 spent 76770/85542/72070; 4v4 Death seed1 60000 two seats alive (one limbo-ish b4), seed7 all defeated 31640 (baseline 34036, chaotic regression noted); audit zero, ops_max <=462680; flat120 default-off 84/4/112 final_hash cd280674714a981d ironmarshal_sim=0.
- Allied still not surviving; lab still not standing in brutal cell. Next lever: lab placement/survival after rebuild queue, or earlier radar protection.

## Lab-survival + playtest package (2026-12-28, feature/lab-survival)
- Diagnosis (Allied 1v1 brutal amazon, baseline defeated 29447):
  lab queued 20611 in crisis rebuild but second relocation
  packed the yard at 22516 before it stood; lab 0 and
  veh2/support 0 all match, waves 0 (main vehicles peaked 10
  under the 14 core gate, infantry inflated to 17), bridge
  repair dispatched 8 times with no capture counter, scout
  legs ended ~3256 (14 orders / 6 reached, targets within 18
  cells of home), neutral capture capped at 2 dispatches /
  frame 24000.
- Kept: bridge-hut repair memory (target tracked, no
  re-dispatch of the same CABHUT for 2700f, bridge_captured
  counter; memory for non-hut neutrals starved the opening
  oil capture, 27508 vs 29626, so hut-only), neutral capture
  extension (frame < 40000, dispatch cap 3, army >= 20,
  radius 50, cooldown 3000), MCV stuck unstick 2700 -> 900f.
  Counters: bridge_captured, idle_engaged, lab_q/stood in the
  playtest status line.
- Ablated harmful, left off behind toggles: lab-first crisis
  rebuild v1 22176 and v2 28414 (lab still never stood --
  queue order is not the lever, relocation timing is), scout
  extension 9 legs 21741 (far targets) / 28634 (same targets,
  crate 0), allied wave core gate 10 -> 26074 (wave fires and
  dies), idle engage for non-guard missions 27275, neutral
  extension strong form (cap4/army16) Death1 41462 vs weak
  form 60000 two alive.
- Acceptance (wasm 0488d831): 1v1 brutal Soviet alive b23
  spent68850 baseline-identical, Allied defeated 37217
  (baseline 29447, spent 81120 vs 57844, lab still 0), Yuri
  alive b5 spent61855 baseline-identical; amazon normal
  b24/29/24 spent76770/85542/72070 baseline-identical; 4v4
  Death seed1 60000 two seats alive, seed7 31606 (baseline
  31640); audit all zero, stopped=no, ops_max <= 364284.
- Left: Allied lab still never stands in the brutal cell
  (relocation packs before placement), Allied still defeated
  37217, scout extension and wave/idle variants ablated
  harmful, bridge_captured 0 in amazon cell (1 in an
  intermediate variant), 4v4 brutal still not won.

## Relocation timing (2026-12-28, feature/relocation-timing)
- Diagnosis (Allied 1v1 brutal amazon, baseline defeated 37217):
  lab queued 20551 in crisis rebuild, second relocation packed
  the yard at 22666 with yard_hp still 100 and defense 120 vs
  enemy 84 -- the building-damage channel fired on building
  loss while the yard itself was untouched, GATECH never stood,
  Prism/Mirage 0 all match, credits 24789 unspent at defeat.
- Kept: lab-in-queue pack delay (Allied only). While the lab is
  in the building queue (queue frame recorded), lab not standing,
  <3600f since queueing, yard_hp >= 70, not doomed/air crisis,
  the pack is held; counter PACK_DELAYS + throttled log. In the
  brutal cell the lab stood between 22666 and 22936, pack then
  proceeded, Allied ran the full 40000 (buildings 0 / objects 0
  limbo at horizon, spent 62799 vs 81120 baseline -- survival
  is limbo-grade, not a functioning base; recorded honestly).
- Ablated: allied third relocation (cap 3) identical 40000
  limbo, third pack never triggers (army/no-pack gates);
  destination anti-pingpong penalty (dest within 25 cells of
  previous yard -8000) defeated 35550; extended delay holding
  5400f past lab standing defeated 33316. Both left off behind
  toggles RELOC_CAP3_ON / DEST_ANTI_PINGPONG_ON.
- Acceptance (wasm 787895c4 pre-format): 1v1 brutal Soviet
  alive b23 spent68850 baseline-identical, Allied alive 40000
  limbo b0 spent62799 (baseline defeated 37217), Yuri alive b5
  spent61855 baseline-identical; amazon normal b24/29/24
  spent76770/85542/72070 baseline-identical; 4v4 Death seed1
  60000 one limbo seat, seed7 31606 -- both identical to a
  same-day main baseline rerun of Death1 (the older "two seats
  alive" line predates lab-survival; no regression this round,
  delay never triggers in Death1, no lab queue log); audit all
  zero, stopped=no, ops_max <= 425528; flat120 default-off
  84/4/112 final_hash cd280674714a981d ironmarshal_sim=0.
- Left: Allied survival is limbo-grade (b0 at horizon), lab
  stands but Prism/Mirage still 0, 4v4 brutal still not won,
  zombie-seat recovery / post-lab composition next.

## Zombie recovery + post-lab composition (2026-12-28, feature/zombie-recovery)
- Diagnosis (Allied 1v1 brutal amazon, baseline alive 40000 limbo
  b0 spent62799): yard wiped 27-30k with war/barracks/refinery/
  lab/radar still standing at 27015 (army 12, harvesters 9), but
  tick() with no yard only called deploy() -- no MCV to deploy, so
  every surviving factory idled, credits piled to 11752, seat
  ended buildings 0 / objects 0. Depot never stood all match
  (Allied build order puts it after the lab; crisis rebuild never
  listed it), so no replacement MCV could ever queue (MCV
  prerequisite war+depot). Lab stood ~22666-27015 but veh core
  was already 0, Prism/Mirage 0.
- Kept: zombie recovery. No yard + no MCV + a production building
  standing: train every visit (replacement MCV first when
  war+depot, Yuri lab, survive; engineer gate bypass when no
  depot), strategy anchored on a surviving building every 4th
  visit with ops budget gate, place ready buildings. Counters
  zombie visits/mcv/eng + depot in the combined status line.
  Allied cell: zombie triggered 28426 (war1 ref3 lab1 depot0),
  still limbo b0 spent62810 (baseline 62799) -- no depot means
  no route back in this cell, recorded honestly.
- Ablated harmful/off: crisis-rebuild depot after lab identical
  (slot never reached, near-yard refinery2 ahead); rebuild
  refinery target 1 defeated 28368; depot before lab defeated
  33399; post-lab Prism/Mirage queue priority identical (never
  triggers, lab stands after veh core < 4); zombie strategy
  every 2nd visit Death1 60000 four seats with buildings but one
  seat stopped on ops budget 53716 (red cell), throttled to
  every 4th.
- Acceptance (wasm 20057e9d): 1v1 brutal Soviet alive b23
  spent68850 baseline-identical, Allied alive 40000 limbo b0
  spent62810, Yuri alive b6 spent74463 (same-day baseline wasm
  identical; BENCH b5/61855 line predates deployed wasm);
  amazon normal b24/29/24 spent76770/85542/72070
  baseline-identical; 4v4 Death seed1 all defeated 59797
  (baseline 60000 one limbo seat, chaos), seed7 all defeated
  42174 (baseline 31606); audit all zero, stopped=no,
  ops_max <= 455917; flat120 default-off 84/4/112 final_hash
  cd280674714a981d ironmarshal_sim=0.
- Left: Allied functional survival (depot/MCV insurance before
  yard loss is the lever, rebuild-order variants all harmful),
  Prism/Mirage production, 4v4 brutal still not won.

## Rules table + depot/MCV insurance (2026-12-28, feature/rules-depot)
- Logan's rule-list idea implemented: prerequisite graph in
  decision.rs Rules table (prereqs_of/missing_prereq/reachable/
  depot_insurance_wanted, slot indices compile-asserted against
  state.rs) mirrored in docs/ironmarshal/RULES.md (building/unit
  prerequisites, decision prerequisites, decision-death list).
  build() queues the deepest missing prerequisite instead of an
  unreachable build-order slot (rule redirect counter; 0 triggers
  in this matrix, mechanism unverified by bench, code-reviewed).
- Diagnosis chain (Allied brutal): depot in crisis-rebuild list
  sat before lab with target 0; enabling it there reproduced
  depot-before-lab defeated 33399 exactly. Early surplus depot
  insurance (frame>=9000 money>=1000 army>=10) queued 9211 and
  Allied defeated 23281 -- early depot is catastrophic, gates
  tightened to frame>=18000 (never fires in 1v1, fires in 4v4).
  Rebuild insurance after lab standing was blocked three ways:
  sequential rebuild loop breaks on refinery2/barracks,
  count_near(lab) misses the old-site lab, money pinned at 1-5.
  Final form: lab standing anywhere + depot 0 + building queue
  free queues depot inside crisis rebuild; queued 25801, depot
  stood by 27015, zombie anchor war1/bar1/ref2/lab1/depot1 at
  27931, replacement MCV queued same tick (queue-cap bypass
  added; cap break previously fired before the zombie check).
  War factory died before the MCV completed (money 5 at 27015),
  so Allied still ends limbo b0 -- insurance chain now reaches
  MCV queue, functional survival still not achieved.
- Acceptance (wasm 02c95d2e): 1v1 brutal Soviet alive b23
  spent68850 baseline-identical; Allied alive 40000 limbo b0
  spent61790 credits14785 (baseline limbo spent62810); Yuri
  alive b6 spent76694 (BENCH b6/74463 is older wasm drift, no
  rule triggers in Yuri cell); amazon normal b24/29/24
  spent76770/85542/72070 baseline-identical; 4v4 Death seed1
  all defeated 58367 (baseline 59797, chaos), seed7 40717
  (baseline 42174), depot insurance fired in both; audit all
  zero, stopped=no, ops_max <= 487353 (Death1 seat2, over 450k
  soft cap, under 500k hard); flat120 default-off 84/4/112
  final_hash cd280674714a981d ironmarshal_sim=0.
- Left: Allied functional survival (MCV completion before war
  death: earlier depot or MCV queue priority), rule redirect
  bench trigger, Prism/Mirage, 4v4 brutal win.
  Deployed wasm a4cfb5a7 (rustfmt + allow-attr only vs bench
  02c95d2e), smoke amazon 3000 stopped=no audit zero.

## MCV completion (2026-12-28, feature/mcv-complete)
- Diagnosis (Allied 1v1 brutal amazon, baseline alive 40000 limbo
  b0 spent61790): depot queued 25801 in crisis rebuild, stood by
  27015, yard hp100 at 27015 wiped by 27916, zombie replacement
  MCV queued 27931 behind a 5-deep vehicle queue, war factory
  died before completion, money 5 at 27015. Crisis evaluation
  early-returns at enemy_power<32, so no pack verdict fired while
  the yard was being wiped under a zero read.
- Kept: MCV queue priority (burst cancel_production of vehicle
  types ahead of the replacement MCV -- host CancelProductionByType
  is all=false, one queued unit per order -- plus infantry/vehicle
  queue freeze while it is pending), Allied insurance MCV (after
  2 relocations, depot+war standing, army<=24, queue before the
  yard falls; queued 26956 army13), war-factory guard+repair
  while pending. Counters MCV_QUEUE_CANCELS /
  INSURANCE_MCV_QUEUED / MCV_GUARDS. Allied cell still limbo b0
  spent62389 credits15730 (baseline 61790/14785) -- MCV still
  does not complete before the war factory dies, functional
  survival NOT achieved, recorded honestly.
- Ablated harmful/off: sell lab+radar + cancel infantry to fund
  the MCV defeated 31933; depot preempting the building queue
  after 2 relocations defeated 32454; forced third pack (Allied,
  depot standing, army<=22/16, cap 3, crisis early-return
  exemption) packs at 26325/26895, MCV redeploys and a functional
  base stands at 30000 (pow3/ref3/lab1 army20 money7050), but
  the seat is then defeated ~32961-33400 -- limbo converted to
  defeat, off. Fourth forced pack dest edge-stuck defeated
  33390. Allied depot-insurance money/defend gate relaxation
  identical (surplus path never reached behind crisis rebuild),
  reverted. Post-third-pack rebuild production-first kept in
  code (relocations>=3 list) but unreachable with forced pack
  off.
- Acceptance (wasm c558f4a8): 1v1 brutal Soviet alive b23
  spent68850 baseline-identical, Allied alive 40000 limbo b0
  spent62389, Yuri alive b6 spent76694 baseline-identical;
  amazon normal b24/29/24 spent76770/85542/72070
  baseline-identical; 4v4 Death seed1 all defeated 58373
  (baseline 58367), seed7 all defeated 42030 (baseline 40717);
  audit all zero, stopped=no, ops_max <= 487504 (Death1 seat2,
  over 450k soft cap, under 500k hard); flat120 default-off
  84/4/112 final_hash cd280674714a981d ironmarshal_sim=0.
- Left: Allied functional survival (MCV build duration vs war
  factory survival window is the binding constraint; forced
  pack proves redeploy works but the third site cannot hold),
  Prism/Mirage, 4v4 brutal win.


## Third-site hold (2026-12-28, feature/third-site)

Diagnosis (amazon seed1 Allied vs Brutal, baseline limbo b0
spent62389): forced third pack redeploys at 79,28, functional
base at 30000 (army16, money2990, war0), enemy peak 21 cells
away, yard dead by 30796, defeated 33400. Destination widening
(80 cells / peak 60 / anti-edge) emptied the scan and fell back
to edge dest 2,73, defeated 32591, reverted. Defense-first
rebuild list alone identical 33400. Earlier pack (army<=24,
26325) defeated 32961. Cap4 forced pack 34522, cap4 crisis-only
fourth pack dest 105,67 (old site) 33184; fourth dest peak>=60
dest 25,30 defeated 35735; cap5 34456; sell old buildings at
pack 32415; wave hold after third arrival identical (wave never
fired). Forced pack converts limbo to defeat in every variant,
so FORCED_PACK stays off.

Kept (Allied, no ally seen = solo seat only; team seats keep
baseline behaviour after 4v4 Death1 regressed 58373 -> 41171
unscoped): relocation cap 4, anti-pingpong destination penalty
from the third relocation, fourth destination peak>=60,
defense-first rebuild list (power2/defense2/AA2), wave hold
12000f after third-or-later arrival. Natural third (27916,
dest 79,28) and fourth (29776, dest 18,53) relocations fire;
Allied alive 40000 limbo b0 spent62564 -- functional survival
still NOT achieved, recorded honestly.

Acceptance (wasm 5b752f06, audit all zero, stopped=no):
1v1 Brutal Soviet alive b23 spent68850 baseline-identical,
Allied alive 40000 limbo b0 spent62564 (baseline limbo
62389), Yuri alive b6 spent76694 baseline-identical; amazon
normal b24/29/24 spent76770/85542/72070 baseline-identical;
4v4 Death seed1 all defeated 50740 (baseline 58373), seed7
36974 (baseline 42030) -- regression recorded, mechanism is
ally-seen gated off in team seats, wasm ops/layout chaos;
ops_max <=443066. flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.
Left: Allied functional survival, Prism/Mirage, 4v4 win.

## Comprehensive plan phase 1 (2026-12-29, feature/comprehensive-plan)

Plan: docs/ironmarshal/AI/PLAN.md (from AI/SIMPLE_SUGGEST.md +
Analysis.pdf). Phase 1 = A1 pick_vehicle short-circuit + B1
defense prereq radar + counters.

Diagnosis: decision.rs own_main<12 early return Main made
Support/Advanced unreachable; Allied main peaked 10 vs Brutal so
Prism/Mirage 0 all match after lab stood. SLOT_DEFENSE prereqs
omitted RADAR (Tesla/Prism tower need it), rebuild loop could
deadlock on async refusals.

Ablations: v1 unconditional fallthrough queued 7 V3 before
15016 in every Soviet cell (standing-only support count
re-queues ratio each visit): amazon b20/69650, b23/76885,
b22/71475, Death1 42677 (baseline 50740), reverted shape.
v2 + veh2/support pipeline accounting (standing+queued,
1800f decay): Soviet b24/74175, amazon7 b27/85754, Death7
48564 but Death1 40874, Yuri b1/50567. v3 lab-gated
fallthrough (pre-lab core-first kept) + pipeline kept.

Acceptance v3 (wasm 94db0c63, audit all zero, stopped=no,
ops_max <=435149): 1v1 Brutal Soviet alive b22 spent71025
(baseline b23/68850), Allied alive 40000 limbo b0 spent62564
baseline-identical (veh2q/supq/blockcore 1/0/1 -- lab stood
~27015 with veh1, one Prism queued, Mirage main>=6 never
held; functional survival still NOT achieved), Yuri alive
b1 spent50567 (baseline b6/76694, regression recorded;
veh2q/supq 0 all match so pipeline inert there, chaos/layout
suspect). amazon normal b24/73475, b28/81925, b24/74516
(baseline b24/76770, b29/85542, b24/72070). 4v4 Death seed1
all defeated 55516 (baseline 50740), seed7 40391 (baseline
36974). flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.
Left: phase 2 MCV/depot dead chains + rebuild prereq cover,
phase 3 enemy memory table, Yuri regression isolate.

## Comprehensive plan phase 2 (2026-12-29, feature/stage2-mcv)

Stage 2 = MCV/depot dead chains + rebuild prereq cover
(AI/PLAN.md A2-A5): rebuild loop missing_prereq redirect with
REBUILD_PREREQ_SKIPS; mcv_pending Factory_Vehicle_Type
validation (confirmed/failed/completed counters, failed
unfreezes + retry); depot_insurance_wanted lab-standing relax
(labs>=1 && money>=400) + DEPOT_INSURANCE_BUILT; LAB_QUEUE_FRAME
normal-order stamp (solo-seat gated) + crisis pack-delay
Factory_Building_Type validation; expansion-saving timeout
switch.

Ablations (Death1): full package 36972 vs baseline 55516.
Isolation: normal-order LAB stamp triggered pack delay in team
seats (all-off still 39985; stamp removed -> 55516
baseline-identical) so stamp is solo-seat gated
(ALLY_SEEN_MAX==0). Expansion-saving timeout on = 42973,
kept off. Rebuild/depot/MCV-validate toggles identical in
Death1 (counters unverified there, mechanism inert).

Acceptance (wasm 94908903, audit all zero, stopped=no,
ops_max <=437308): 1v1 Brutal Soviet alive b22 spent71025,
Allied alive 40000 limbo b0 spent62564, Yuri alive b1
spent50567 -- all baseline-identical; amazon normal
b24/73475, b28/81925, b24/74516 baseline-identical; 4v4
Death seed1 all defeated 55516, seed7 40391
baseline-identical. flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.
Left: stage 3 enemy memory table, Allied functional survival,
counter trigger proof in forced scenarios.

## Stage 3 trigger audit + enemy memory (2026-12-29, feature/stage3-intel)

Gate-blocked counters (s3gate status line, 16 gates) for the six
playtest complaints. Findings (final wasm 77e10b0b): bridge repair
blocked mainly by no on-map engineer (Sov56/Yuri63/Allied35-40,
risky ~0); neutral capture Allied no-eng 17 + other 27, army gate
0; scout blocked 87-111 (Defend/legs exhausted); crate far/no-unit
Sov46/Yuri50; idle enemy-at-feet filtered by mission Sov55/
Yuri149/Allied15 (IDLE_ENGAGE widening ablated harmful earlier,
kept off); attack blocked by main-core gate Sov718/Allied345/
Yuri129 + wave gate 201-286; MCV wait Death seats 121-242;
budget block Death seats up to 436.

Enemy memory: 24-slot Visible-only table, 5400-frame expiry,
recorded zero-extra-scan inside visible_enemy_building loop.
Reads: wave target fallback before scout waypoint, retarget
fallback, crisis destination penalty near remembered buildings
(MEM_USED Death1 12, Death7 17 -- real decision reads, not
inert). Ablations: scan-time recording ops flipped budget gates
Death1 55516->46218/41128, one seat ops-stopped at throttled
variant; near-oil army16 + scout reissue package Allied alive
b5 functional but Death1 46218, reverted; remembered-target
utility +2000 Death1 44832, reverted; mem-defense in verdict
inert/harmful, count-only.

Acceptance (audit all zero, stopped=no, ops_max <=447025):
1v1 Brutal Soviet alive b22 spent71025 baseline-identical,
Yuri alive b1 spent50567 baseline-identical, Allied DEFEATED
38501 spent67943 (baseline limbo b0/62564 -- regression, the
b5-functional package cost Death1; recorded honestly).
amazon normal b24/73475, b28/81925, b24/74516 identical.
4v4 Death seed1 all defeated 55516 baseline-identical,
seed7 47471 (baseline 40391, improved). flat120 default-off
84/4/112 final_hash cd280674714a981d ironmarshal_sim=0.
Left: Allied functional survival, engineer availability chain
(bridge/neutral root), 4v4 win vs Brutal, stage 4 rules audit.

## Engineer availability chain (2026-12-29, feature/engineer-chain)

Diagnosis (stage-3 s3gate): bridge repair and neutral capture
both starve on "no on-map engineer" (bridge Sov56/Yuri63/
Allied35-40, neutral Allied17), not risk gates. Engineer
production was: standing cap 1, gate Sov money>=3000/army>=14,
Allied/Yuri >=6000/>=18, 4500-frame requeue cooldown, queued
behind the deep infantry fill loop; bridge/neutral/steal all
grabbed the first on-map engineer with no reservation.
Yuri never queues one at all in 1v1 Brutal (queued0/max0,
gateblk3032 -- gate never aligns; result baseline-identical).

Counters: engchain queued/max/task_b/n/s/resblk/gateblk/
coolblk/team/houses in the 3000-frame status line. Refactor
(queue_engineer extraction + counters, all switches off)
Allied baseline-identical 38501/67943 -- inert.

Ablations (Allied 1v1 Brutal, baseline defeated 38501):
all five on 15568 disaster; task reservation only 25555
(blocks bridge, resblk2); reserve2 only identical (second
engineer never passes gate); low gate 1500/12 -> 11670
disaster; queue-first only ALIVE 40000 b1 GATECH spent67948
(the gain: replacement engineer queues ahead of infantry
fill); cooldown-fast only identical; queue+reserve+cooldown
+task-reserve 31544 (resblk17, neutral no-eng 86).
Team seats: queue+reserve+cooldown Death1 55516->40865
(queued4/seat, bridge dispatch spam task_b up to 24,
infantry starved); replacement-only priority 38707;
queue-first alone Death1 47419. Solo gating iterations:
ALLY_SEEN_MAX==0 false-solo early; Ally relation matches
watcher/civilian (5 houses, false team); ally-intent
property detection works (1v1 team0/houses1, Death team1/
houses4) but Death engineer queues tick766 before first
3000-frame check, so solo also requires frame>=3000.
Soviet solo chain amazon seed1 b24->b0/objects8, so solo
chain is Allied-only (gate 6000/18 makes replacement delay
fatal; Soviet gate is lower). Retained: ENG_RESERVE2 +
ENG_QUEUE_FIRST + ENG_COOLDOWN_FAST, solo Allied seat only
(want2, cooldown1500, replacement priority); gate-low and
task-reserve off, code kept for ablation.

Acceptance wasm 020d9406 (audit all zero, stopped=no,
ops_max <=448514): 1v1 Brutal Soviet alive b22 spent71025
baseline-identical, Yuri alive b1 spent50567 identical,
Allied ALIVE 40000 b1 (GATECH) objects11 spent67948
(baseline defeated 38501; engchain queued3/max1/task_b2/
task_n3). amazon normal b24/73475, b28/81925, b24/74516
baseline-identical. 4v4 Death seed1 all defeated 47419
(baseline 55516 -- regression from counter/team-check ops
trajectory shift in team seats, recorded honestly; chain
itself solo-Allied gated), seed7 47471 baseline-identical.
flat120 default-off 84/4/112 final_hash cd280674714a981d
ironmarshal_sim=0.
Left: team-seat engineer availability (chain harmful there),
Yuri engineer gate never aligns, Allied functional base
(b1 lab only), 4v4 win vs Brutal.

## Stage 4 rules audit + counters (2026-12-29, feature/stage4-rules)

Probe: start() now logs every side-table type name the engine
rules do not resolve (TYPE_UNRESOLVED + side/slot/name). First
probe found five dead slots beyond the known YGAT: Allied hero
TANYA, Yuri aircraft DISC, naval/naval2 BOOMER, support MAGNET.
Candidate probe confirmed real names resolve: TANY, DISK, BSUB,
TELE (also MIND/CAOS/VIRUS resolve, unused). Fixed side table;
Yuri anti_air is now empty (no dedicated AA vehicle; aliasing
YTNK would double-collect in collect_army, gatling main is the
AA arm). B3: prereqs_of support Soviet = war+radar (V3), Allied/
Yuri war+lab, matching economy queue guard. B4 shipyard prereq
kept refinery in table; queue gate additionally requires radar+
3 refineries+frame28500, so bench never isolates the INI edge;
recorded unverified in RULES.md. Yuri defense prereq still
barracks-only, unverified.

Counters (s4 status line): type_unres/rule_redir/qref/ref_other/
waveblk/waveheld/nopack/coolblk/shiprej/navalq/swq. Trigger
proof: type_unres 0 all cells after fix; qref 189-282, waveblk
88-828, waveheld 0-383, nopack Allied brutal 37, coolblk
165-299, navalq Allied brutal 193 / Soviet 4, swq 0-4.
rule_redir 0 and shiprej 0 in every cell incl BayOPigs forced
water cell (shipyard never queued there) -- unverified, honest.

Acceptance wasm c9e4492a (audit zero, stopped=no, ops_max
<=481203 Death1 over 450k soft cap, under 500k hard):
1v1 Brutal Soviet alive b22 spent71025 baseline-identical;
Allied alive 40000 b2 objects17 spent74922 (baseline b1
spent67948, hero TANY now queueable); Yuri alive b1 spent50567
baseline-identical (DISK/BSUB/TELE slots live, cell unchanged).
amazon normal b24/73475, b28/81925, b24/74516 identical.
4v4 Death seed1 all defeated 51742 (baseline 47419 improved),
seed7 47471 identical. BayOPigs normal alive b28 spent81135.
flat120 default-off 84/4/112 final_hash cd280674714a981d sim=0.
Left: rule_redir/shiprej trigger proof, shipyard+yuri-defense
INI prereq edges, team-seat engineer, 4v4 win vs Brutal,
stage 5 navy/deployment/rendering.

## Team-seat engineer (2026-12-29, feature/team-engineer)

Diagnosis: team seats already queue plenty of engineers under the
retained want-1/no-priority path -- Death1 baseline (wasm
f41e36b6, stage4) queued 5-6/seat, task_b 9-15, max standing 1,
yet s3gate bridge_no_eng still 37-52. Availability does not
follow queue count: engineers die or walk far on repeated
neutral dispatches and replacements drain the infantry queue.
All-switches-off refactor Death1 51742 baseline-identical
(inert proof). Counters: engchain gains tcapblk/tdispblk.

Ablations (Death1, baseline all defeated 51742, Death7 47471):
- team total-queued cap 3 (zombie/opening-oil exempt):
  Death1 56317 (cap bound once, seat5 4th queue at 34381
  blocked), Death7 47471 baseline-identical. RETAINED.
- cap 2: Death1 53717 but seat2 ops-stopped 36016, native AI
  takeover -- red cell, rejected.
- dispatch discipline (team re-dispatch 2700, non-hut radius
  30): Death1 ran 60000 but seat3 ops-stopped 27001 and seat1
  limbo b0 -- red cell, rejected.
- want-2 team + cooldown 3000: Death1 29884 disaster.
- priority replacement team: Death1 41071, task_b 24 spam
  (confirms engineer-chain finding); cap3+priority identical
  41071 (cap never binds before the seats fall).

Acceptance (wasm 9607d8ca, audit all zero, stopped=no,
ops_max <=482036 Death1 over 450k soft cap under 500k hard):
1v1 Brutal Soviet alive b22 spent71025, Allied alive b2
spent74922, Yuri alive b1 spent50567 -- all baseline-identical
(team gate inert solo). amazon normal b24/73475, b28/81925,
b24/74516 identical. 4v4 Death seed1 all defeated 56317
(baseline 51742), seed7 47471 identical. Still no 4v4 win vs
Brutal; single-seed Death1 gain is one blocked queue, chaos
caveat recorded. flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.
Left: team engineer survival/dispatch quality (want2/priority/
dispatch all harmful or ops-red), Yuri engineer gate, stage 5.

## Stage 5 navy / unit deployment (2026-12-29, feature/stage5-navy)

Rendering explicitly last, not this round. Diagnosis first:
capital ships (DRED/CARRIER) were queued but naval_sortie only
collected NAVAL, so the bombardment arm never sailed; shipyard
gate audit (s5 shipblk_f/r/m) showed frame<28500 blocks ~798
visits then money<1000 blocks on water maps (BayOPigs 339,
Pacific 119) while amazon aligns and queues ~31000; GI/GGI
deploy was never toggled; support (V3/Mirage/Magnetron) had no
standoff. Counters: s5 status line shipblk_f/r/m,
navalcap/retreat, gi_dep/undep/max, standoff/supseen.

Mechanisms (one switch each): NAVY_USE (capital in sortie,
hurt ships retreat to shipyard, wave-target fallback, shipyard
money gate dropped -- queue pays over build time), GI_DEPLOY
(toggle by Prop::Deployed read, Defend near yard), SUPPORT_
STANDOFF (support with nearby enemies steps 6 cells yardward).

Ablations: all-on Allied Brutal alive b2 -> defeated 32470
(gi_dep 254 orders, deployed peak 2: defend recall undeploys,
toggle churn), Death1 two seats alive b4/b3 at 60000 (GI chaos,
not retained on that evidence). No-GI: Allied b2 and Death1
56317 baseline-identical; standoff alone amz13 b24->26,
Pacific b22->23. GI v2 (GGI-only, threat gate, 900f cooldown):
Allied limbo b0, gi_dep 37, deployed peak 0 -- toggle/deployed
read does not stick in bench; Death1 all defeated 33089.
GI_DEPLOY retained OFF, code kept. Shipyard money-gate drop
isolated (v3 = no-GI + money0): BayOPigs shipyard queues,
b28->29 spent80175; Pacific shipyard still 0 (water check,
unverified); Death1/Allied baseline-identical. Naval capital/
retreat counters 0 in every cell -- capital ships never stand
in bench (fleet cap/money), unverified, honest.

Acceptance (final wasm bd4acf80, audit zero, stopped=no,
ops_max<=487632): 1v1 Brutal Soviet alive b23 spent69184
(baseline b22/71025, shipyard queues earlier), Allied alive
b2 spent74922 identical, Yuri alive b1 spent50567 identical.
amazon normal b24/67575, b28/76772, b26/73450 (baselines
b24/73475, b28/81925, b24/74516).
BayOPigs b29/80175 (baseline b28/81135), Pacific b23/73007
(baseline b22/73215). 4v4 Death seed1 all defeated 56317,
seed7 47471, baseline-identical; still no 4v4 win vs Brutal.
flat120 default-off 84/4/112 final_hash cd280674714a981d
ironmarshal_sim=0.
Left: GI deploy toggle semantics, capital-ship production/
sortie trigger, Pacific water check, rendering last.

## 4v4 Brutal push (2026-12-29, feature/4v4-brutal)

Diagnosis (stage5 wasm bd4acf80): Death1 all defeated 56317,
Death7 47471, PowdrKeg seed1 28174, Roulette seed1 49596.
Bot spent 58-89k/seat Death1 vs Brutal 136-185k; enemy
buildings_lost 0/0/0/1 -- waves never break a base.
Superweapons never queue (normal 33000 frame gate +
refineries>=3 never align in crushed seats; swq/sw_launches
0). Seats go zombie yardless with depot 0 (no MCV route);
expansion MCV never queues (depot prerequisite late).
All-switches-off refactor Death1 56317 baseline-identical.

Ablations (one switch each, team-seat gated, Death1/7;
baselines 56317/47471):
- SW_TEAM_EARLY (frame>=18000, ref>=2, offensive slot):
  Death1 39683 disaster -- building queue drain. OFF.
- DEPOT_TEAM_EARLY (frame>=12000 money>=600 army>=8):
  Death1/7 baseline-identical, gate never aligns earlier
  than existing insurance. OFF (inert).
- EXPAND_TEAM_EARLY (frame+3000 money+800 army+4):
  Death1/7 baseline-identical, depot prerequisite binds.
  OFF (inert).
- TEAM_HARD_PARAMS (hard row at normal seat): Death1
  57945 (+1628) but Death7 37609 disaster. OFF.
- AID_BIG (aid cap 14, cooldown 900): Death1 50443,
  Death7 32842, both worse. OFF.
- WAVE_TEAM_HOLD (cooldown 3900, attack 24, reserve 40):
  Death1 35765, Death7 31982 disaster. OFF.
No mechanism retained; all six switches ship OFF, code kept
for ablation. The 4v4 gap is economy throughput under Brutal
income handicap, not a single gate: every tempo change
either never aligns or starves a seat.
Acceptance (final wasm 0ee3cb97, all switches OFF, audit
zero, stopped=no, ops_max<=487632): 4v4 Death1 56317 /
Death7 47471 / PowdrKeg 28174 / Roulette 49596, all
baseline-identical, still no 4v4 win vs Brutal. 1v1 Brutal
Soviet alive b23/69184, Allied alive b2/74922, Yuri alive
b1/50567 identical. amazon b24/67575, b28/76772, b26/73450
identical. flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.
Left: economy throughput under rush (refinery/harvester
survival), zombie-seat depot route, SW queue alignment,
rendering last.

## Rush economy (2026-12-29, feature/rush-economy)

Logan guidance: economy is not more refineries/harvesters --
max 4 harvesters per refinery, count by claimed territory /
ore / refineries; Yuri slave miner IS the harvester, no
extras; balance income against fast troops/buildings, some
static defense can be fewer (troops grow dynamically in
move/attack/harass/retreat); Floating Disc drains economy,
thief steals money. Diagnosis: flat 3/refinery cap 18 with
refinery target 5 wanted 15 harvesters; Yuri queued extra
SMIN on top of slave miners; defense caps 8/4/2. Counters:
s6 harv_want/peak, yuri_blk, defskip, disc, thief_q/disp.

Ablations (baselines: Death1 56317 / Death7 47471 /
PowdrKeg 28174 / Roulette 49596; 1v1 Brutal Sov b23/69184,
All b2/74922, Yuri b1/50567):
- All-on v1 (balance 2/refinery early, Yuri want=refineries,
  lean defense, steal): disaster -- Sov defeated 20329, All
  20233, Yuri 22474, Death1 35467, Death7 37318. 2/refinery
  starves income exactly as the old Allied ablation showed.
- Balance off: Sov b25/75481 (lean defense gain), Yuri slave
  still defeated 22474, Death1 34541 / Death7 29354.
- Yuri slave off too: Death1 56317 / Death7 47471 baseline-
  identical, Sov b25, All b2, Yuri b1 identical. Lean
  defense is the solo gain, inert in team seats.
- Balance v2 (base 3/refinery, 4 only with 2 yards + surplus
  cash + army, caps 4/refinery and 14 total): Death1 55091,
  Death7 identical, Sov b25 identical. Retained as the cap
  discipline Logan asked for; small Death1 cost recorded.
- Yuri slave v2 (want = 2x refineries: slave + at most one
  extra): solo Yuri b1/50567 -> b4/65934, but team Death1
  44413 / Death7 29756; solo gate (ALLY_SEEN_MAX==0, frame
  >=3000 and >=15000 variants) still Death1 46046 -- gate
  inseparable in team seats. YURI_SLAVE retained OFF, code
  kept for ablation.
- ECON_STEAL: thief/disc counters 0 in every cell -- THIEF
  type/gates never align and Yuri disc never sorties in
  bench. Code kept, unverified, honest.

Acceptance (final wasm, audit zero, stopped=no): matrix in
target/rush-final4. flat120 default-off 84/4/112 final_hash
cd280674714a981d ironmarshal_sim=0.
Left: 4v4 win vs Brutal (economy throughput gap remains),
thief/disc trigger proof, rendering last.

## Brutal breakthrough (2026-12-29, feature/brutal-breakthrough)

Worktree D:/temp_desktop/Proj/IronMarshal-brutal off origin/main
2b22cb80f7. Retail RA2 dir C:\games\Red\red2\WESTWOOD\RA2YR; fast
sim-bench (namespace 34a3228e043f27d0). Parallel runner scripts and
logs under target/brutal-lab/ (git-ignored).

Merged-HEAD baseline (head-base): cut65 alive b35(-0) e-8 sp108k/71k
(no win); Sov brutal alive b25(-2) e-0 sp75k/136k; Allied brutal DEAD
25282; Yuri brutal alive b3(-10); amz1/7/13 alive (1/4/0 enemy bldg
lost); 4v4 DEAD death1 35739 / death7 39685 / powdrkeg 29877 /
roulette 42638 (roulette stopped=yes, ops_max 497415).

Root causes established by probes and official --ai-report-dir:
- Wasm queue_production executes asynchronously via due commands
  (apply_one_due_command; default_input_delay_ticks() = 15; verified
  by engine Backtrace trace). Bot visits every 15 ticks and read stale
  Factory.Vehicle.Queued (excluding submitted-but-unexecuted orders),
  re-submitted each visit and flooded the land Vehicle queue to its cap
  (vqueued=30 constant for 11k frames). Non-core choices (HTK x6-8,
  V3 x4-5, APOC x5, Kirov ZEP x2 at cost 2000, SMCV 3000) clogged the
  queue and drove on_hold cash stalls; credits pinned at 2-20.
- Low-power spiral: POWER targets capped at 5 (power_plant_wanted
  standing<6), so with 6 power plants standing the bot never queued
  power while BUILD_ORDER kept adding power-draining buildings -> lp=1
  locked from ~38k tick onward in base.
- Brutal Original AI (Allied seat in default amazon cell) turtles with
  GAPILL x9-11, ATESLA x4-9 prism towers, SREF/MGTK/BFRT armor, ORCA jets
  and GGI. Yet built-in VERA AI on the SAME player economy beats it.

Failed / negative ablations (recorded honestly):
- E1 harvester pipeline throttle: Sov DEAD 20329, Yuri DEAD 22474 (same
  income-famine signature as 2/refinery starvation) -> OFF.
- Half-full miner Enter-refinery nudge (M1 single-var): lowers turnover
  (cut65 spent 108k->81k) though cut65 e-lost hit 16 -> OFF.
- Bare engineer raids on enemy buildings (M3 single-var): Sov DEAD 19764,
  All DEAD 14657 -> excluded bare raids. (Neutral oil wells differ: see
  KD1 wins below.)
- Vehicle-front / pure-tank partitions on legacy waves (M2/S6): Allied
  all-brutal stays byte-identical DEAD 25282 (zero waves launched before
  death); pure-tank waves on pure JIT cut cut65 kills from 20 to 9.
- Early AA-pipeline attempts (B1/S3) had an implementation bug:
  AA_PIPELINE increment was left inside `if AA_PIPELINE_ON` (false), so
  queued AA never incremented the pipe -> recorded for transparency.

Positive milestones:
- Pure single-item JIT war-factory production (order 1 unit only when
  Factory.Vehicle.Queued==0 and Vehicle.Type==0 and >=90f since last
  order; VEHICLE + <=2 AA + <=8 harvesters; slow Kirov kept out of land
  queue): cut65 kills rose 8 -> 20 (Brutal left with 7 buildings, ours
  0 lost); 4v4 death1 survived to 60000 with 2/4 seats alive and 420k
  spent (baseline 35739 all-dead, 203k spent).
- Built-in VERA AI fair-economy reference: vera,hard WON at tick 32725
  (Brutal 41/41 razed, VERA b39 lost 0); vera,hard cut65 WON at 24286
  (b37 lost 0); 4v4 vera x4 vs hard x4 Death seed1 WON at 32133 (all 4
  Brutal razed, 4/4 VERA alive, bldg losses 1/0/3/0). Official samples
  recipe: early engineer capture of 3-4 neutral oil wells CAOILD, 6
  refineries + 12 harvesters, 12 scout DOGs for fog, radar + LAB then
  Kirov ZEP mass (4 -> 9 -> 22 ZEPs) with 6-7 war factories.

KD1 — Kirov Doctrine (new module src/kirov_doc.rs, KIROV_DOC_ON=true;
commit f9fffc575f):
- 1v1 Soviet Brutal (sov-brutal): WIN at tick 35373 (Brutal 0 buildings
  / defeated, ours b12 lost 13, spent 79k/100k).
- cut65 touchstone: WIN at tick 39550 (Brutal 28/28 razed, ours b26
  lost 0, spent 107k/51k).
- Normal amazon seeds: amz1 WIN 31752, amz7 WIN 31581, amz13 WIN 35804.
- All five wins: bot_audit all zero, stopped=no, ops_max 191651-296073.
- Still failing: all-brutal DEAD 12048 (Allied fast air uses separate
  Aircraft factory queue, so kd_train reading land vq==0 looped on air
  and never built Grizzly armor); yuri-brutal DEAD 39694; 4v4 brutal
  cells DEAD 32940-44732 with some seats stopped=yes on per-frame ops
  budget (must profile & cap ops).
- Pathfinding default-off guard: flat120 final_hash cd280674714a981d,
  ironmarshal_sim=0 unchanged.

### KD6 faction baseline and Allied aircraft cap (2026-12-30)

KD3b (`da5d943229`) separated Allied aircraft and vehicle queues and gave
no-yard recovery its own entry path. KD6 (`7fb64c0e14`) added single-order
infantry production with ready-product pickup, and queues Yuri's `NAPSIS`
before `YATECH`. Retail `Group(Radar)` contains `NAPSIS`, not `YAGRND`;
`DISK` and `ZEP` use Vehicle, `ORCA` uses Aircraft. KD6 wins **6/11**
standard skirmishes: `sov-brutal` 34947, `cut65` 39550, normal `amz1/7/13`
31752/31581/35804, and 4v4 `roulette` 35420 (4/4 Bot seats alive).
The `flat120` crossing is a separate guard, not a skirmish.

Expanded 1v1 panel: 20 retail maps (Arena, Barrel, BayOPigs, Break, Carville,
Dustbowl, GoldSt, Grinder, Hills, Kaliforn, Killer, NewHghts, Oceansid,
Potomac, Rockets, Roulette, Round, Shrapnel, Tower, Valley), seed 1, up to
60000 ticks, `normal,hard`, America or Yuri vs Russia. KD6 wins 4/40:
Allied Roulette 49074 and Yuri Arena, Carville and Kaliforn. Separate
additional Allied seed panel (8 matches): Carville/Roulette/Kaliforn
seeds 7 and 13; Amazon seeds 3 and 13. It was not used to generate candidate
caps. These deterministic panels are not population win-rate estimates.

| Allied ORCA cap | Expanded 1v1 | Additional Allied seeds | Standard | 4v4 Roulette (all 4 seats alive) | Standard ops max |
|---:|---|---|---:|---:|---:|
| 16 (KD6) | 4/40 | 1/8 | 6/11 | 35420 | 394109 |
| **4 (keep)** | **5/40** (+Carville) | **2/8** (+Roulette seed 13) | **6/11** | 44492 | **323638** |
| 6 | 5/40 (+Carville) | 1/8 | 6/11 | 37594 | 323638 |
| 8 | 5/40 (+Kaliforn) | 2/8 (+Kaliforn seed 13) | 6/11 | 42341 | 453374 |

Each cap retained all four KD6 expanded wins and all six standard wins.
Cap 4 makes Allied Carville seed 1 a win at 26090 with no buildings lost;
Allied Roulette seed 1 improves to 44677, and seed 13 wins at 42203
(previously unfinished at 60000). It matches cap 8 on extra wins while
staying below the 400000 soft ops budget, and outperforms cap 6 on the
extra seed panel. Trade-off: standard 4v4 Roulette takes 9072 more ticks
and loses 23 buildings vs KD6's 10; it still eliminates all opponents.
Standard `death1`, `death7`, and `powdrkeg` outcomes/ticks are unchanged.
Amazon seed 1 Allied/Yuri still lose (28493/30803); changing the air cap
alone is not a solution for that map. Only `kd_air_queue_other` changed;
construction, Soviet production, Yuri DISK and fog visibility are untouched.

Cap 4 validation: 59 skirmishes (40 + 8 + 11) used the same Wasm binary,
rebuilt byte-for-byte from the retained source. Every Bot seat reports
`domains=0xf`, `stopped=no`, and zero `bot_audit`; maximum ops 342280/500000.
`ironmarshal_sim=0000000000000000`; default-off `flat120` hash remains
`cd280674714a981d`. Local evidence: `wide-kd6`, `wide-v-oca{4,6,8}`,
`hold-kd6`, `hold-v-oca{4,6,8}`, `kd6-napsis`, `std-v-oca{4,6,8}`,
`resumed-flat120` under `target/brutal-lab/`.

Rolled back: Yuri DISK cap 10 lost Kaliforn (3/40 total); stopping engineer
replacement after tick 15000 lost Yuri Carville (3/40); KD22's combined
Yuri ground rewrite and Allied air/ground rewrite managed only 1/40.
Native domain-release trials on a Normal Bot seat did not substitute VERA:
Original AI production without its own force/team logic under-produced,
and passing force targeting to Original AI lost the Soviet mass-air wins.
Do not adopt those strategy bundles from single-map survival results.

### Yuri isolation and team economy follow-up (2026-12-30)

Baseline: `b44d3de1f3` (Allied ORCA cap 4). Each Yuri variant below
changed one decision. Screen: seven expanded Yuri maps, standard 1v1
Yuri Amazon and four standard 4v4 games. Baseline screen wins: Yuri
Arena, Carville, Kaliforn, and 4v4 Roulette. Audit zero/stopped=no for
all screen cells; single-seat and team outcomes were judged separately.

- `y-ref2` (early second Yuri refinery before NAPSIS): gained Yuri Roulette
  (35471) but lost Arena and Kaliforn. Death seed 1 and PowdrKeg changed
  from all defeated to 4/4 alive at 60000 with one Brutal seat eliminated
  in each. Death seed 7 lost its surviving seat. Rejected as a universal
  build-order change; its team-only form was tested separately.
- `y-psy2` (two psychic towers after lab): survives Yuri Amazon but
  sacrifices all three established expanded wins and the 4v4 win;
  worst ops 453933.
- `v-yt10` (Gatling target 5 -> 10 before discs): wins Potomac in 57598,
  retains Arena and Carville but loses Kaliforn; worst ops 420133.
- `y-wave6` (six discs instead of four to attack a visible building):
  Death seed 7 ends with 4/4 alive, but none of the three Yuri wins
  survive. Do not use as a universal raid threshold.
- `y-cd1200` (keep, Yuri ground-wave cooldown 2400 -> 1200): the
  full Yuri map panel retains 3/20 wins, eight extra Yuri seeds retain
  1/8 (Arena seed 7), and the 11 standard matches retain all six wins.
  Kaliforn seed 1 improves 39327 -> 37013; 4v4 Roulette 44492 -> 43546
  (4/4 alive, same 23 own buildings lost). The force-size gate, air
  strategy and home-defense threshold are unchanged. All 39 measured
  skirmishes report audit zero, stopped=no, domains=0xf and max ops
  323638/500000; the separate `flat120` guard matches. Evidence:
  `yscreen-y-cd1200`, `r2-y-cd1200-wide`, `yhold-y-cd1200`, and
  `std-y-cd1200` (latter six standard skirmishes + crossing).
- Explicit Soviet mirror with the accepted Wasm (`Russia,Russia`, Amazon
  seed 1, `normal,hard`, no income cut): wins at 32736, six buildings
  lost, opponent eliminated, ops 171747. The default `sov-brutal` cell
  is against Allied Original AI. Evidence: `confirmed-factions`.

AI reports for baseline Death seed 1, PowdrKeg, and Roulette reproduce
exact match hashes (`rep-oca4-*`). On Death, the first total refinery
losses for Bot seats 1–4 are sampled at ticks 17715/13425/17160/15660.
Seat 4 loses its yard at 9900; on PowdrKeg seat 1 loses its yard at
10860. These early seat collapses happen before mass air is online;
remaining cash alone does not restore production if the yard and war
factory are gone. Compare to winning Roulette: the Yuri seat reaches
22 discs on-map; it peaks at only five on Death and three on PowdrKeg.
Report evidence supports a base/mining survival bottleneck, not a
claim that a particular enemy unit caused the early losses.

Team follow-up (the unchanged 4v4 win remains a hard regression guard):
- `t-ref2`: use the early second refinery only for a Yuri seat with a
  live playable teammate. Three protected Yuri solo wins reproduced.
  Death1 and PowdrKeg retain 4/4 at 60000 vs 3/4 enemies, and Roulette
  wins at 41131, but Death7 reverts from one survivor to all out at
  50648. Moving the slot after NAPSIS or after the lab loses the early
  survival improvement and worsens PowdrKeg (42969, all out).
- With team-only `t-ref2` as the comparison, raising Yuri's visible-target
  disc wave from four to six improves Death1 and saves all four on Death7,
  but loses Roulette and leaves all four opponents alive on PowdrKeg.
- `t-rebuild-ref`: preempt a non-power build only after losing the last
  refinery. Death1 survives longer (all out at 53421), but PowdrKeg dies
  earlier (35044) and Death7/Roulette do not improve. Prevention looks
  more valuable than reactive rebuilding.
- `t-ref-guard-live`: shift the existing home defense rally toward a
  threatened refinery (visible enemies only). Death1 goes from 0 to 4
  survivors, Death7 from 1 to 3, PowdrKeg ends 4v1 at 60000. Rejected as
  written: Roulette no longer wins and worst ops is 424924. An earlier
  prototype counted non-playing allied houses as teammates; the final
  test requires a living teammate with faction units and reproduced the
  solo tactical outcomes. On top of the accepted cooldown, limiting
  refinery guarding to tick <21000 or to at most two refineries still
  loses Roulette; the latter improves Death7 to 3/4 surviving but leaves
  Death1 all out at 33774. Both are rejected. No team experiment was
  accepted on survival alone.

Team evidence: `r2-t-ref2`, `r2-t-rebuild-ref`, `r2-t-ref-guard-live`,
`r3-t-ref2-*`, and `r4-t-ref-guard-*`, under `target/brutal-lab/`.

## AI 2.x 第二轮（2026-12-31，feature/ai-2x-next 67a3a437f5）

合并上游引擎 `3400e9e562` 后重测基线（Wasm `d872643a6d` / `23d2dd8f`）：
sov-brutal WIN 34947，all-brutal LOSS 28493，yuri-brutal LOSS 30803，
amz1 WIN 31752，amz7 WIN 31760，amz13 DRAW 40000，cut65 WIN 39550，
death1 LOSS 44750，death7 DRAW 60000（4/4 对 4/4），powdrkeg LOSS 52747，
roulette WIN 43546（ops 392013）。合并引擎的 flat120 无 Bot 哈希为
`d1d94e344859438c`（合并前 `cd280674714a981d`，由上游 110 个提交改变）。

本轮改动：可见扫描按敌方房舍轮流翻页 + 批量 `get_many` 六属性 + 显示层
识别基洛夫；扫描缓存前 8 敌建筑供 `kd_pick_enemy_building`；矿石点可见袭扰；
`operations/squad.rs` 护矿任务生命周期（2 单位、预备队 4、清场 180 帧、
超时 2400 帧、冷却 300 帧）；守家防空集火与 30 格内集结；`estimator::upsert`
单趟化。

关键发现：
- 引擎按 Wasm 指令计 ops：扫描每个候选约 1,300–1,800 ops，主要来自循环体
  本身而非宿主调用。逐建筑 `building_weight` 的 44 项查表在 4v4 一次扫描里
  占 120–150k ops；改为扫描内局部类型缓存后 256 候选扫描约 210–240k。
- 按房舍扫描必须用 `visible_enemies(me()).owned_by(...)`（保留 `seen_by`），
  否则 `Visible`/`Relation` 子句在无视角下恒假，扫描候选为 0（exp14–17 回归
  根因）。敌方房舍列表要用 `Find::houses` 关系查询，不能只从靠近基地的敌人
  学习，否则只扫到 1 个房舍（roulette 由胜转平）。
- 护矿小队是 Death7 退步的直接因素：去掉护矿后 Death7 回到 60,000 平局
  2/4 对 2/4，但 Roulette 阵亡 2/4 席、尤里跌回败局；收紧派发（仅单目标或
  近家威胁 <2）同样丢掉尤里平局，故保留现状并记录退步。
- 结果（`150649cd`）：sov WIN 36332，all LOSS 34344，yuri DRAW 40000，
  amz1 WIN 34145，amz7 WIN 32043，amz13 WIN 37950，cut65 WIN 38791，
  death1 DRAW 60000（4/4 对 4/4），death7 LOSS 45552，powdrkeg DRAW 60000
  （4/4 对 3/4），roulette WIN 38828（4/4 对 0/4）；全部 stopped=no、
  audit=0、domains=0xf，ops 最高 333749。
- 原始日志：`target/ai2x-lab/final1`、`exp19`、`exp25`–`exp28`、`bis-noescort`、
  `escX`、`escY`、`dbgops26/27`（阶段 ops 剖析）。

## 第三轮（2026-12-31 试玩反馈修复）

Wasm `14b0e93bc5842b93255ed6e6112e6572c21b8e20c28843cdc049f4827f50399c`（`feature/ai-2x-playtest`）。结果（`target/ai2x-lab/p15`、`p16`、`p16b`）：
sov WIN 32558，all DRAW 40000，yuri DRAW 40000，amz1 WIN 35919，amz7 WIN 33202，
amz13 WIN 35481，cut65 WIN 39629，death1 DRAW 60000（4/4 对 4/4），
death7 DRAW 60000（3/4 对 4/4），powdrkeg LOSS 37148（退步），roulette LOSS 44592（退步）；
全部 stopped=no、audit=0、domains=0xf，ops 最高 344283；flat120 无 Bot 哈希
`d1d94e344859438c`。

本轮改动：护矿小队守点改为矿点朝敌人 2–6 格拦截点、释放后回基地、基地 15 格内
优先防空单位、派发冷却 150 帧；守家阈值 4→2、冷却 450→360、峰值 ≤14 格时
attack-move 敌人格、跳过已交战单位；MCV 部署等待停下（卡住 300 帧强制继续）+
12 次拒部署走回旧基地格 + 无基地时 8 格环护卫；矿车卡桥 300 帧驶回精炼厂；
`harvester_care` 威胁护卫分支删除；可见扫描候选上限 256→160。

关键发现（消融日志 `z0`–`z3`、`x0`–`x3`、`y0`–`y2`、`w1`–`w4`、`p14`–`p19`）：
- 危机搬家在瘦身现役经济下有害：ETA 主动触发在 6,466 帧打包满血基地，4 席全灭
  于 27,430；非 ETA（仅被压制时）触发仍把 death1 从 60,000 平局变 32,901 败局。
- 开局跑图 opening（36,119）、harvester_care 重派（30,250）、idle_regroup+全阵营
  侦察犬（29,640）都让 death1 退步，默认关闭（开关在 `runtime/mod.rs`）。
- 守家阈值 1 + 峰值追击过激（sov 变平局、death1 败 41,835）；2/360/14 格调参
  保住了 sov 胜局与 death1 平局，但 roulette/powdrkeg 退步。
- 扫描相位与位置极敏感：把扫描挪到 tick 顶部或改油井/侦察犬/空袭相位都会让
  death1 或 sov/yuri 退步，保持基线相位。
- 扫描候选 256→160 把 4v4 扫描 ops 从 ~280–340k 降到 ~190–210k。
- 原始日志：`target/ai2x-lab/p15`（sov、death1）、`p16`（all、yuri、amz1/7/13、
  cut65、flat120）、`p16b`（death7、powdrkeg、roulette）。

## 第四轮（2026-12-31 决策修复）

Wasm `42d65aee51c1c0d966b3329b794bb4c334646d15b22d18853bd12d8d97cfb1d0`
（`feature/ai-2x-decisions`）。结果（`target/ai2x-lab/k2`）：
sov WIN 27233，all DRAW 40000，yuri DRAW 40000，amz1 WIN 32325，amz7 WIN 21348，
amz13 WIN 25028，cut65 WIN 28289，death1 **WIN 59288（4/4 对 0/4）**，
death7 DRAW 60000（2/4 对 4/4），powdrkeg DRAW 60000（1/4 对 4/4），
roulette **WIN 58985（4/4 对 0/4）**；全部 stopped=no、audit=0、domains=0xf，
ops 最高 357372；flat120 无 Bot 哈希 `d1d94e344859438c`。

本轮改动（均为决策修复）：苏军兵营取成品（旧代码苏军第一只狗 ready 后兵营
永久卡死 → 0 工程师、0 侦察狗、不占油井）；尤里 SMIN 总数 3（旧规则 5 座
精炼厂只有 1 辆 SMIN）；苏军生产顺序主战坦克 8/防空车 2 优先于基洛夫、
基洛夫解锁后仍补坦克与防空；苏/尤里地面波次门槛 14→8、尤里坦克目标 5→8
（盟军保持 6 Prism 或 14 辆，降到 12 会让 all 变败）；无可见敌建筑时向
公共起点航点推进（`scout_target` 保持目标直到到达/超时）、记忆目标 9,000
帧过期；扫描先取 45 格内可见敌人再补房舍分页（开放寻址去重），防止侦察
视野把远处敌人塞满 160 候选导致 `THREAT_NEAR` 漏报。

消融：苏军 6 狗侦察 death1 LOSS 36140、2 狗 DRAW 4/4 对 4/4、只造不派
DRAW 2/4；全阵营狗侦察 all LOSS 19606、yuri LOSS 28807；基洛夫留 2 架
守家 + 6 狗 death1 LOSS 35458。原始日志：`target/ai2x-lab/k2`（完整矩阵）、
`b1`、`c1`–`c3`、`d1`–`d2`、`e1`–`e2`、`g1`–`g3`、`h1`、`j1`、`k1`、`m1`。

## 第五轮（2026-12-31 拟人化开局与经济管理）

Wasm `6455e44d788b8509c37ed53fc258476267a5ee7b4b67f9cc1230d82ab21b2290`
（`feature/ai-2x-eco`，46,169 字节）。默认构建在标准矩阵 11 格与 flat120 上逐格
复现第四轮（`target/ai2x-lab/r6`）：sov WIN 27233，all DRAW 40000，yuri DRAW 40000，
amz1 WIN 32325，amz7 WIN 21348，amz13 WIN 25028，cut65 WIN 28289，
death1 WIN 59288（4/4 对 0/4），death7 DRAW 60000（2/4 对 4/4），
powdrkeg DRAW 60000（1/4 对 4/4），roulette WIN 58985（4/4 对 0/4）；全部
stopped=no、audit=0、domains=0xf，ops 最高 357374，11 局 resell=0；
flat120 无 Bot 哈希 `d1d94e344859438c`。

本轮按试玩建议实现：苏军兵营优先开局（`KD_OPEN_BAR_FIRST`）、开局单只侦察狗
探雾（`KD_SCOUT_DOGS`，指定一只走公共航点）、按附近矿田格数限制精炼厂数量
（`KD_ECO_REF_CAP_ON`，25 格/厂、半径 28、上限 5）、每精炼厂最多 4 辆矿车
硬上限（`KD_ECO_HARV_PER_REF=4`）、矿车不足时建精炼厂再卖掉（`KD_ECO_RESELL_ON`，
`place_ex(..., resell=true)` 放基地旁、`kd_ref_count()` 排除临时厂）、尤里
YAREFN+SMIN 合并统计（`kd_yuri_mines()`，`KD_ECO_YURI_CAP`）。除 4 辆/厂硬上限
与建卖兜底外均默认关闭：消融中兵营优先让 PowDrKeg 平局转败（苏军 28463，苏+尤里
53027），单狗让 PowDrKeg 败 44018（只造不派 43789、延迟 8000 帧 27035），矿田
上限单独开让 death1 由胜转平（4/4 对 2/4）；兵营优先+单狗+上限组合（`rW`/`rX`/
`rAQ`）让 sov 23395、amz1 27668、cut65 27032 更快、Death7 4/4 对 1/4、roulette
WIN 46619，但 Death1 平 4/4 对 2/4、PowDrKeg 败 34159，是唯一退步格；尤里上限
4/6 破 Death1（41416/54165）与 yuri 1v1（上限 6 败 36270）；建卖在 `rX` Death7
触发（23746 排队 harv 11 → 25051 卖掉 harv 13 → 25111/27271 → 28216/29806 →
30796/35131）。详细数据见 `docs/ironmarshal/AI-2.0-VALIDATION.md` 第五阶段。

## 第六轮（2026-12-31 Plan/Trigger 分层与开局默认）

Wasm `f332f5530c0b8178162ee0139708adbdc2453c8d8dd9e5e628620b7955251ccc`
（`feature/ai-2x-plan`，49,216 字节）。矩阵（`target/ai2x-lab/plan5`，同哈希的
`plan4` 补 sov/amz13/roulette/death1）：sov WIN 23395，all DRAW 40000，
yuri DRAW 40000，amz1 WIN 27668，amz7 WIN 23438，amz13 WIN 25669，cut65 WIN
27032，death1 DRAW 60000（4/4 对 3/4），death7 LOSS 55336，powdrkeg LOSS 32910，
roulette WIN 43335（4/4 对 0/4）；全部 stopped=no、audit=0、domains=0xf，ops 最高
415781（roulette 单席，超 400k 验证目标但低于 500k 硬上限），11 局 resell=0；
flat120 无 Bot 哈希 `d1d94e344859438c`。

本轮把固定决策抽成纯逻辑 `strategic/plan.rs`：`Doctrine`（默认打开苏军兵营优先、
单只侦察狗、矿田精炼厂上限 25 格/厂上限 5、4 矿车/厂硬上限与建卖兜底）、
`build_order` 数据表、`Trigger`/`PlanStep`/`PlanState`（侦察狗走 `opening_dog_step`，
开局阶段 `opening_phase`）、Rule 纯函数（矿车/精炼厂/建卖/矿田测量）与建造通道
仲裁 `choose_build`（电力 > 计划步骤 > 建卖）；矿田调查改成分页推进
（`kd_ore_survey_step`，每访问一页，达到 101 格即停）。单测 plan.rs 6 项、policy.rs
3 项通过。与第五阶段相比 1v1 更快、roulette 提前获胜，但 death1 胜转平（4/4 对
3/4）、death7/powdrkeg 平转败，作为下一轮战场决策修复目标；架构与迁移表见
`docs/ironmarshal/AI-2.0-ARCHITECTURE.md`，验收见 `AI-2.0-VALIDATION.md` 第六阶段。

## 第七轮（2026-12-31 通道租约与战场规则）

Wasm `7a281638594f5e2f563b9728c6fee65bc83bdd35d35deb854f8abc4ad33f086e`
（`feature/ai-2x-arbiter`，50,252 字节）。矩阵（`target/ai2x-lab/arb4`）：
sov WIN 23395，all DRAW 40000，yuri DRAW 40000，amz1 WIN 27668，amz7 WIN 23438，
amz13 WIN 25669，cut65 WIN 27032，death1 DRAW 60000（4/4 对 3/4），
death7 **DRAW 60000（4/4 对 4/4，由 LOSS 55336 转平）**，powdrkeg LOSS 32898，
roulette WIN 46185（4/4 对 0/4）；全部 stopped=no、audit=0、domains=0xf，ops 最高
363196（全部低于 400000），death7 resell=1、其余 resell=0；flat120 无 Bot 哈希
`d1d94e344859438c`。

本轮补齐架构：`TriggerMode::{Once,While,Edge}` + `PlanState::step_active`；
尤里兵营优先建造表（`yuri_bar_first`）；`OrderOwner`/`OrderLease` 与
`operations/orders.rs` 48 槽租约表（defense/strike/squad/expedition 登记与检查，
Defense=Strike 同级可互相覆盖，低优先级 Escort/Scout 不可抢占）；战场规则
`defend_recall_radius2`（威胁≥4 或家边无防守时全图召回）与 `wave_send_count`
（威胁≥2 时波次只投入一半）。单测 plan.rs 9 项、policy.rs 3 项。消融：严格
Defense>Strike 使 Death1 1/4；严格 Strike>Defense 使 all LOSS 28439；护矿候选
过滤租约使 all LOSS 28439；关闭尤里兵营优先后 Death1 3/4、Death7 LOSS 53531；
关闭守家全图召回+威胁波次保留后 Death1 LOSS 0/4；关闭租约后 Death1 4/4 对 3/4、
Death7 4/4 对 4/4。PowDrKeg 仍 LOSS，为下一轮目标；详见
`docs/ironmarshal/AI-2.0-VALIDATION.md` 第七阶段。
