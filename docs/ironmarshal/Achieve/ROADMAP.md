# IronMarshal（铁帅）路线图

IronMarshal 是 [VERA20K](https://github.com/YuriPlanet/vera20k) 的一个开源 fork，
目标是在不破坏原版手感与确定性锁步的前提下，系统性改善大部队寻路的拥堵问题
（桥、窄路、基地出口在单位很多时堵死），并在此之上提供可扩展的 AI 指挥官与
单机调试工具。

本项目是改版 fork，不是 VERA20K 官方发行；与上游的关系、许可证与品牌说明见
仓库根目录 README 顶部声明与 `LEGAL.md`。原版游戏素材需自备，本项目不分发任何
原版素材。

## 四层划分

| 层 | 内容 | 主要切入点 |
| --- | --- | --- |
| engine-patch | 寻路拥堵治理（核心） | `src/sim/pathfinding/`（Corridor A*）、`src/sim/movement/`（跟车/文件顺序/请求批处理） |
| ai-bot | AI 指挥官 | VERA Wasm bot 座位（`crates/wasm-ext`、`src/sim/ext_modules/`），随 fork 发布给玩家 |
| trainer | 单机/离线调试面板 | 扩展现有 `src/sim/cheats.rs` CheatFlags 与 Cheat Panel，仅离线、关回放、不进联机 |
| bench | 量化拥堵场景 | `sim-bench` / `vera20k-play` 无头场景，固定种子 A/B 对照 + frame hash 回归 |

## 硬约束（所有寻路改动必须遵守）

- **独立 opt-in + 自有兼容身份**：改变寻路结果的改动必须有自己的开关并进入
  模拟配置哈希，默认行为与上游一致；不藏在 build feature 后面。
- **确定性**：定点/精确舍入数值、种子化 `SimRng`、稳定 id 全序平局裁决、
  寻路预算按展开步数计；`src/architecture_guards/` 守卫必须全绿。
- **预约类状态必须是模拟状态**（可存档、可哈希、全端同序提交），不能是本地缓存。
- **准入不变**：拥堵信息只影响成本估计，不授予进格准入；格子准入仍走
  `classify_foot_entry_step`。

## 堵车治理方案（按性价比排序）

1. **拥堵代价增强**：在现有 code-2 链计价（`core.rs::code2_multiplier`）之上
   加区域拥堵场成本，让后队自动分流平行路线。只改成本，不改准入/移动规则。
2. **瓶颈单行道/批次调度**：给桥跨、窄口加跨帧方向承诺，单方向放行、
   入口外排队、超时/队长触发换向。直接治桥上对向顶牛。
3. **优先级与让行**：按任务/兵种分级，低优先级在瓶颈入口延迟或让行，
   带老化机制防饿死。与方案 2 组合。
4. **预约表（瓶颈格限定）**：提前预约未来帧的瓶颈格。用 bench 数据决定是否需要。
5. **流场（tiled flow field）**：大规模同目的地行军的终局方案，按上游
   pathfinding README 的落地条件做独立 opt-in 模式。仅在 1–3 不够时启动。

横切优化：寻路请求洪泛治理（`path_batch.rs` 去重/合并/延期公平性）。

## 里程碑

- [x] **M0 基线**：fork 建立，开发机构建通过（fast profile），游戏可正常进入。
- [x] **M1 bench 骨架**（2026-12-25 完成）：`sim-bench --scenario crossing`
  对穿场景 + 零售地图桥簇打印，到达/死亡/卡死/重寻路请求/展开步/final hash
  自动采集，固定种子 A/B 对照（数据见 `BENCH.md`）。
- [x] **M2 诊断叠层**（2026-12-30 完成）：作弊面板新增「诊断」标签页
  （第 6 页）开关全部 7 个只读叠层 + Bot 席位选择；新增拥堵热力
  （Ctrl+Shift+G：A* 实时密度快照，绿→红，阵营视图含洋红敌情接触）与
  桥方向锁状态（Ctrl+Shift+D：方向/放行/争夺暂停、出口走廊、两端等待
  数）；点击单位看路线沿用既有 O 叠层（蓝线 + 步序编号 + 粉红下一步 +
  黄终点），并入诊断页提示。只读访问器，默认关，不改模拟/存档/哈希。
- [x] **M3 拥堵代价 v1**（2026-12-25 完成）：opt-in `--congestion alpha`
  区域拥堵场。alpha=0.5 窄桥到达 20→60，但平地对穿单调变差
  （84→62），不能默认开启（见下「定版组合」与「已否方案」）。
- [x] **M4 瓶颈方向调度 v1**（2026-12-25 完成）：桥跨方向锁
  （`--bridge-lock`，状态进存档/哈希）+ 桥区停火 + 等待后撤 + 出口走廊
  流定价，窄桥到达 20→61、死亡 0。批次计量/目的地疏散实测更差，未采用。
- [x] **M4b 平地让行**（2026-12-25 完成）：opt-in `--yield beta`
  靠右车道势 + 对向流定价，平地对穿 84→102、宽桥 95→100。
- [x] **M4c/M4d 接口批次保持**（2026-12-25 完成）：周期批次保持
  （让行方向整列等待、优先方向穿行）+ 作用域限定（长途行程 + 密度豁免），
  平地对穿 84→133 且其它场景不劣化（定版组合见下）。
- [x] **M5a ai-bot 骨架**（2026-12-26 完成）：Logan 拍板 Wasm+Rust。
  `bots/ironmarshal-bot/` 座位 bot，经济+战略骨架（建造序/采矿/
  不屯兵/达标进攻/HFSM），sim-bench --bot 验收存活、预算与
  audit 全零（数字见 BENCH.md）。M5b 经济深化完成（2026-12-26，amazon
  normal 获胜，见 BENCH.md）；M5c 战术微操完成（2026-12-26，防守微操定版、进攻微操消融否决，见 BENCH.md）；M5e-1 骚扰+空军完成（2026-12-26，骚扰多种子负收益收紧门槛、空军 4bot 出击返航，见 BENCH.md）；M5d 危机/ETA+影响力地图完成（2026-12-26，IM/危机转移判定/引擎只读瓶颈接口，见 BENCH.md）；M5e-2 防守伏击/双路/围魏救赵完成（2026-12-26，逐打法消融，见 BENCH.md）；M5e-3 英雄/限定风筝/防守诱敌完成（2026-12-26，三项门槛未满足未触发、消融中性，待建筑放置修复后重估，见 BENCH.md）；Bot 四档分级规划已写入 AI-DESIGN（简单/普通/困难/铁帅，引擎 Difficulty 映射前三档、只调参数不作弊）。
- [ ] **M6 评估预约表/流场**：待定。用现有数据看，定价+方向承诺+批次
  保持已覆盖主要场景，启动 spike 前先做多地图验证与默认开启前置条件。

## 2026-12-25 状态：定版 opt-in 组合

全部机制默认关闭，默认关时四组基线 final hash 与上游逐字一致
（flat120 `cd280674714a981d`、Potomac `3f9a6226fb213b17`、
BayOPigs `e9dac7df8fbd5f9f`、Death `2f0564cb3d487924`；
种子 `0x5EED0001`，3600 tick，数字以 `BENCH.md` 为准）。

**平地/宽桥定版**：
`--yield 0.5 --interface-lock-hold-trip 48 --interface-lock-hold-density 26`

| 场景 | 关 | 定版 |
| --- | --- | --- |
| flat120 平地对穿 200 MTNK 到达/死亡/卡死 | 84/4/112 | **133/11/56** |
| BayOPigs 宽桥 100 MTNK | 95/3/2 | **100/0/0** |
| Potomac 窄桥 100 MTNK | 20/6/74 | 18/4/74（窄桥用下面组合） |
| Death march 2000 坦克 请求/延后/展开 | 388,074/280,617/1.65 亿 | 449,192/330,757/0.56 亿 |

**窄桥定版**：
`--bridge-lock --bridge-lock-holdfire --bridge-lock-setback 4 --bridge-lock-clear 6`
Potomac 窄桥到达 20→**61**、死亡 6→**0**、最终卡死 74→39、换向 3
（反向不再饿死）。残余瓶颈是入口/出口排队秩序与批次时序，
不是桥面物理吞吐（单车道理论流量 3600 tick 约 277 辆）。

**默认开启前置条件**（未满足前保持 opt-in）：

- [x] 多地图验证：96 格矩阵（2026-12-26 FINAL）adaptive 与
  adaptive+faction 标红均清零（见 VALIDATION-2026-12-26-FINAL.md）。
- [x] 桥区停火语义 Logan 确认（2026-12-26）：接受 M4e 版，只压
  被动索敌，显式攻击命令永不覆盖。
- [x] 定价分流的战略取舍 Logan 确认（2026-12-26）：默认开启
  候选带 `--faction` 只数友军，保进攻意图（见下「战略绕路」）。
- [x] 车队所有权（2026-12-26 feature/convoy-ownership）：玩家
  新命令经命令接收器同步取消 yield 并退出车队，机制恢复不再
  覆盖 owner 命令（见 BENCH.md 语义三决策节）。
- [x] 兼容身份（联机同步，2026-12-26 feature/compat-identity）：
  配置指纹（全关 0=上游身份；convoy 语义变化后为
  `ironmarshal-sim-v2`）进存档头+配置本体序列化恢复、回放头+
  startup 记录配置、world_hash 条件折叠；LAN 握手折叠进
  rules 词，游戏内开关落地后 join 传真实指纹（见 BENCH.md
  兼容身份节与游戏内开关节）。
- [x] 游戏内机制开关 + LAN 真实指纹接入（2026-12-26
  feature/ingame-switch）：遭遇战/房间级开关「IronMarshal
  Pathfinding / 铁帅寻路增强」默认关，开启 =
  adaptive+faction 定版组合，房主决定随房间 options 同步；
  LAN join 传真实指纹、可证明不一致时拒绝（限制见 BENCH.md
  游戏内开关节）。
- [ ] 默认开启本身：以上满足后由 Logan 拍板默认组合
  （候选 `--adaptive --faction`）与开启范围。

## 战略绕路结论

- **批次保持（hold）不改路线**：只执法移动步（让行相位内不迈出前进的
  一步），搜索与路径不变，单位走原路、只是出发晚。
- **桥方向锁不绕路**：只决定谁先过桥；等待者 urgency 被压制，
  正是为防止等待者绕去平行远桥（不压制时实测会绕）。
- **定价类（拥堵场、yield 对向流）有界但能改选路**：附加代价封顶，
  不会为一小撮单位绕半张图；但整条走廊堵满、平行路线只贵一点时
  A* 会分流（如 Potomac 分流去第二座桥）。分流通常有益，但若进攻意图
  就是压这一座桥则违背意图——故定价类保持 opt-in，取舍待 Logan 拍板。

## 已否方案（实测更差，勿重蹈）

| 方案 | 结果 |
| --- | --- |
| 批次计量（限制同时上桥数） | 上限越小越差，N=4 到达 10（基底 61）；桥面堆满的压力本身是出口队列 shuffle 的推进力 |
| 目的地疏散 | 55 < 基底 61，扰动车队 shuffle 脆弱平衡 |
| 准入冻结（出口走廊/车道准入） | 走廊冻结到达 6–37；车道准入 18–79 且重寻路洪泛 |
| 主动驱逐到横移槽位 | 6–32，槽位被占/穿不过队列，命令恢复不可靠 |
| 移动层横移让步 | 平地 75/81 < 基线 84，恢复目的地不可靠 |
| 短批次换向（t_max=300） | 窄桥到达 25，排水被出口堵死；批次越长越好，默认 1200 |
| yield + congestion 同开 | 平地 67、窄桥 25，互相拖累，不要默认同开 |
| 接触后才批次保持 | 平地 86–96，太晚；保持必须在相遇前生效（整列出发地等待） |
| 只保持 plain Move 的作用域限定 | 无效：attack-move 在移动层 mission 同样是 Move |

## 新想法：友军优先级 / 敌方策略（Logan 2026-12-25 提出，待排期）

现状：所有已实现机制都不分敌我——拥堵场/yield 流场数所有单位，
桥方向锁先认领者先过，批次保持按轴不管是谁。Logan 提出：
自己/友军部队窄路同行应避让/统一行进/优先级行进，
遭遇敌方部队用其它策略。

**友军三层**（优化）：

1. 车队级瓶颈承诺：同命令/同目的地部队编成车队，车队内不互相定价、
   不互相保持，整体作为一个批次过瓶颈（引擎已有 group_pace 编队配速，
   缺瓶颈处车队级承诺；Death march 请求爆炸一半是自家单位互相重寻路）。
2. 优先级行进：按命令类型（攻击移动 > 普通移动）、单位价值、
   矿车高优先级（矿车停了经济就停）排序，低优先级主动等待/位移让行
   （定价抽不出锁死单位，让行必须是等待或主动位移），带老化防饿死。
3. 慢车让快车：同向窄路检测后方更快单位接近，慢车横移一格让超车，
   而非整队陪跑排队。

**敌方三防**（正确性，先做）：

1. 锁不被敌方利用：一辆敌方单位先认领桥方向，我方整队被迫等待甚至
   堵在桥口挨打——方向认领按阵营加权，或敌方在桥区时锁失效回归战斗。
2. 桥区停火遇敌解除：停火只能对友军等待者生效，敌方出现立即解除，
   否则等于进桥区不许打。
3. 保持敌情中断：批次保持冻结我方整列时敌方在打即排队挨打，
   视野内敌方能打到等待列时立刻释放保持。
   （利用敌方过桥在出口列队是 ai-bot 战术层，不是寻路层职责。）

**顺序与排期**：先敌我区分 + 敌情中断（正确性），后友军优先级（优化）。
需新 bench 场景：友军对穿、敌我桥口相遇、矿车被车队堵。
排期未定，待 Logan 排期，与 M5 ai-bot、多地图验证并列候选。

## 品牌与发布清单（发布前必须完成）

- [ ] 替换上游品牌美术（README hero 图、截图、图标、启动画面等独立品牌资产）
- [ ] 二进制/窗口标题/关于页改名 IronMarshal，保留上游归属说明
- [ ] README 中上游下载链接、徽章、社区链接改为本项目或明确标注为上游
- [ ] 发布包不含任何原版素材；`VERA.INI` 等本机配置不进仓库

## 工作流

- `main` 只跟上游同步，不直接提交；改动开 `feature/<主题>` 分支，
  验证后 PR 合回本 fork 的 `main`。
- 构建/测试走 `python -m tools.cargo_run -- <cargo 参数>`
  （该脚本只接受 build/test/check/clippy/rustc；运行直接执行
  `target/fast/vera20k.exe` 或用普通 `cargo run`）。
- 同步上游：`git fetch upstream` 后 merge/rebase；上游活跃，动手前先复核切入点。

- M5f (2026-12-26): building placement stall fixed -- defense factory
  queue polled/placed, lab before defense, queue watchdog. Buildings
  9 -> 25-30, hero/lure trigger. See BENCH.md M5f section.
- Bot tiers (2026-12-26): seat Difficulty maps easy/normal/hard
  (hard = Marshal, plan A); parameters only, audit zero all tiers;
  normal reproduces M5f baseline item for item, easy clearly weaker,
  hard gradient modest/mixed on two seeds. See BENCH.md tiers section.
- Playtest fixes (2026-12-26/27): spacing/exit-corridor placement,
  power margin cap, expansion MCV, harvester strike recovery,
  sell-blocker, blow/repair bridge mutex, ally aid/coordination,
  own-congestion self-adjustment, navy/AA-memory/air-normalisation.
  Mixed bench vs same-parameter old wasm (seed1/7 better, seed13
  worse); several counters evaluated but untriggered in bench.
  See BENCH.md playtest section.
- Bot tier UI (2026-12-27): dropdown lists IronMarshal
  Novice/Standard/Expert per bot; tier carried by the row type
  into launch difficulty. Bot-seat multipliers already neutral
  (player Normal row). See BENCH.md tier UI section.

- Combined arms (2026-12-27): support arm, AA/AT infantry,
  conditional AA defenses, air-aware crisis relocation, looser
  multi-yard expansion, Kirov/capital-ship production. Mixed bench
  (seed1 economy up, seed7 worse, seed13 better); several
  over-aggressive variants ablated and reverted. See BENCH.md
  combined-arms section and COMBINED-ARMS.md.
- Bot hardening (2026-12-27): wave discipline/reserve (seed7
  defeat -> alive), service depot unlocks expansion MCV
  (seed1 yards=2), crisis destination radius bug fixed
  (air+ground relocations trigger; survival still open),
  Americans AMRADR radar + Allied order/GGI/threshold,
  ops_max 312k-411k -> 175k-350k. See BENCH.md bot-hardening
  section.
- Crisis survival (2026-12-27): far early-warning rings (ground
  45 / air 70 cells), farther scored destination, 300-frame escort
  guard + pursuit intercept, escort scatter unblocks MCV deploy,
  air-only stop-loss sell, post-move rebuild priority. seed13
  buildings 0 -> 14 alive; seed1/7/4-bot item-identical; 1v3 hard
  still loses MCV. See BENCH.md crisis-survival section.
- Bot hardening 2 (2026-12-27): Allied advanced-vehicle money
  gate 2000 -> 700 + Mirage 1:4 (seed13 defeat -> alive buildings
  24, seed1 buildings 2 -> 17); rich-spend drains post-rebuild
  credit pile (13229 -> 6805); cost-based defense power,
  enemy-house convergence + doomed-convergence trigger, two-phase
  pack-up, crisis-insurance MCV (1v3 trigger 10606 -> 8866 but
  MCV still never unlimboes under fire, defeated 11882);
  invalid -1 type-ref guard stops bot-stop. See BENCH.md
  bot-hardening-2 section.
- Repack fix (2026-12-27): crisis pack-up used SellBuilding
  (refund only, no MCV -- Logan saw the yard simply sold live);
  now UndeployBuilding (delegated-redeploy conversion),
  pack-delay footprint clearing with jobs paused, escort leads
  to destination instead of guarding/clustering on the MCV.
  1v3 hard defeated 11882 -> alive at 20000, two relocations
  arrived; seed1/7/Allied item-identical. See BENCH.md
  repack-fix section.

## Platform checklist (approved 2026-12-27)

Upstream already ships four platforms; IronMarshal changes are
cross-platform Rust (pathfinding presets, Wasm bot, tier UI).
Release packaging should cover all of them:

- [ ] Windows: current dev/playtest platform (fast build, Bots/
      wasm deployment, in-game pathfinding toggle verified).
- [ ] Linux build verification: cargo build + AppImage
      packaging; bot wasm deployment path (Bots/ next to the
      binary / AppImage working dir); IronMarshal pathfinding
      toggle + compatibility fingerprint check in a skirmish.
- [ ] Android build verification: NDK / cargo-ndk build; bot
      wasm deployment path on device storage; touch UI
      adaptation assessment (skirmish setup rows, bot tier
      dropdown, pathfinding toggle reachability).
- [ ] macOS: upstream-supported; verify at release time.
- [ ] Release: multi-platform packages from one tag, bot wasm
      bundled in each, GPL-3.0 + LEGAL.md notices included.

- 2026-12-27 upstream sync: 108 commits to c3308ed8b3 merged on
  chore/upstream-sync-2026-12-27; default-off hashes unchanged;
  merge save-layout writer 0x8CAE_1FA1; bot smoke alive, audit zero.
- 2026-12-27 AI audit + 4v4: docs/ironmarshal/AI-AUDIT-2026-12-27.md;
  economy-throughput upgrade ablated (hoard46/cooldown1950/reserve32/
  harvester18/surplus3500); 4v4 vs Brutal/VERA still lost (handicaps
  documented), amazon seeds alive. Next: early-rush survival,
  superweapon SDK surface, team-game playbook gates.
- 2026-12-27 early-rush survival: doomed-yard bypass, ally aid
  team rescale, insurance MCV earlier, economy-first build order
  (ref3+depot before lab), wave main>=14, AA cap4. 1v1 Brutal
  alive 40000 (was defeated 36560); 1v2 Brutal 27480; 4v4 VERA
  survival 17741->20921, 4v4 Brutal 30877 (worse than audit
  39677, no win yet -- target remains 4v4 vs Brutal won).
- 2026-12-27 team play: ally-aid root cause was NearbyEnemyCount
  Sight= radius (worst_threat <=1 all match); detection now
  counts visible enemies within 12 cells of ally buildings,
  300-frame cadence, aid cap 8, own-threat guard. Relocation
  ally-cluster destination bonus, rebuild queue depth 2, joint
  wave-target bonus. 4v4 Brutal survival 30877->38255, mixed
  team win 43133, 4v4 VERA 17568 (worse than 20921, honest);
  amazon identical, audit zero. Next: multi-front special
  (Logan 2026-12-27: VERA AA support arrives in seconds via
  fog+team but multi-front is weak; RA3 AI multi-front is the
  model) -- frontal feint + flank harass + air/para home raid
  simultaneously, sector division, dual-route + harass gates
  open together in team games; superweapon SDK surface.
- 2026-12-27 superweapon SDK surface: interface already existed
  host+SDK end to end (find scope 8, Ready/ChargePercent, order
  kind 19); audit assumption corrected, no engine change, no
  compat bump. Bot builds super buildings (expert frame>=15000,
  standard >=33000, lab+ref3) and fires: offensive to fresh
  intel/far peak >30 cells from yard, Iron Curtain on yard
  under threat, Chronosphere two-stage warp. Trigger proven
  amazon hard 90k (Iron Curtain 80206, nuke 84706, no refusal);
  amazon normal mixed vs baseline, 4v4 Brutal 38255 identical.
  Next: multi-front special.
- 2026-12-27 multi-front special: real sector division (map span
  from start waypoints, amazon 76/2 sectors, Death 123/4),
  front_cap scheduling + 40% occupation/reserve guardrails,
  mf_peak counter; harass/dual gates rescaled for team games
  (dual local-influence instead of total enemy power, feint
  flank fallback, converge-on-exit; harass reserve-side pick, no
  routine recall). Dual+harass fire, mf_peak 2; amazon all seeds
  better than superweapon baseline; 4v4 Brutal 38255 -> 40340,
  VERA 17568 identical, mixed team win -> loss 43133 (honest).
  Air line still 0 (production money gates), 3 simultaneous
  lines unproven. Next: air production/para line, dual army gate
  in 4v4, economy throughput for the 4v4 Brutal win.
- 2026-12-27 air line + three fronts: probe counters found
  three stacked blocks -- production money gate never aligns
  (credits pinned near zero, same root as superweapons),
  Factory_Aircraft_Queued reads 0 in production (eight-Kirov
  pipeline starved armor), Kirov Ammo reads 0 forever. Fix:
  no money gate, one airframe at a time with own pipeline
  accounting + watchdog, late-economy gate, slow-air ammo
  exempt + 2700 sortie, wave-target intel fallback,
  combined-arms wave (wing>=2 lowers armor core to 10).
  amazon all seeds better than multi-front baseline, air
  strikes fire, mf_peak 3 proven seed7 (wave+dual+air);
  Allied seat defeated -> alive, air x6, mf_peak 3. 1v1
  Brutal and 4v4 Brutal 40340 / mixed 43133 item-identical
  (air does not queue in crushed 4v4 economy; mixed loss is
  not multi-front drain). Next: 4v4 economy throughput /
  early survival for the Brutal win, para-drop line.
- 2026-12-27 4v4 early survival: diagnosis -- all seats
  crisis-relocate by ~14600, Allied seat deploy-stalled
  14686->29986+ (fixed +-6/8 retry offsets), credits pile /
  low spent pattern on PowdrKeg/Roulette, Yuri Slave Miner
  queue blocks vehicles (harvesters read 0, veh 3 at 15000).
  Kept only deploy retry radius escalation 6->42: Death7
  30477->31507, PowdrKeg identical, Roulette ~identical,
  Death1 40340->30313 (baseline outlier; all production
  parameter ablations -- Yuri want 0/2, war2-before-radar,
  queue6, attack24, reserve40, both_jobs -- worse or mixed,
  recorded in BENCH). amazon/1v1 Brutal item-identical,
  audit zero. Next: crisis relocation churn/destination
  quality within ops budget.

- Crisis relocation quality (2026-12-27): air gate 52/1.5x AA + 9000-frame second-relocation cooldown; 4v4 Brutal survival Death1 45391 / Death7 42588 / PowdrKeg 26818 / Roulette 34025, still no 4v4 win; ops_max 460155 soft-cap overage noted.
- Destination scoring + ops throttle + bot-label i18n fix
  (2026-12-27): crisis destination deferred until verdict
  (eight find pages no longer paid per crisis eval), ore-
  density term in destination score, playbook budget gate;
  zh-CN/zh-TW tier labels were literal mojibake in the ini
  (double-encoded), BotChoice now "Bot: {name}". Next:
  opening playbook (scout dog/brute, crates, neutral
  capture oil/hospital, garrison probe, close-start
  bunker/rush/engineer-steal/wall branch) -- gap assessment
  in AI-DESIGN.

- Opening playbook (2026-12-27): scout dog/brute 3-leg
  route, crate pickup (host NAME_OVERLAY name lookup),
  neutral capture oil/machine/hospital/airport (on-map
  engineer, army>=22 gate), close-start infantry+one
  defense, garrison Enter probe (0 candidates on 4 maps),
  engineer-steal probe 0 triggers, wall deferred.
  amazon seed7/13 much better than all-off, seed1
  buildings worse; 4v4 Death1 45960 vs 45391 baseline,
  still no win, ops_max 489388 watch. Next: garrison
  city-map trigger, steal/wall, ops trim.

- Ops throttle + seed1 money pile (2026-12-27): budget
  gates tightened (bridge/superweapon 300k, playbook 280k
  remaining); 4v4 Death1 45960 identical, ops_max
  489388 -> 471593 (450k soft cap still over; 300k gate
  cliff to 39956). Seed1 money pile diagnosed as late
  relocation churn + production-bound spend; rich-defense /
  deep-queue / rebuild-throttle / rotation-6 ablations all
  worse, reverted (BENCH). Next: relocation frequency.
- Bot module split done (2026-12-27, pure refactor): lib.rs
  6102 -> state 1158 / economy 1696 / opening 489 /
  strategy 759 / tactics 1442 / crisis 559 / lib 39,
  decision.rs pure core unchanged. Bench item-identical:
  amazon 14/57840, 23/80405, 20/64862; 4v4 Death1 45960;
  flat120 hash cd280674714a981d (BENCH).

## 2026-12-27 转移频率治理轮（feature/relocation-frequency）

- [x] 转移诊断：非连环失控，八组阈值消融全败，阈值局部最优，不再盲调。
- [x] MCV 展开重试卡死修复（等待走完再展开、护卫/矿车散开）。
- [x] 命令 64 上限修复（缓冲 96 + 32 分批 attack-move）。
- [x] idle 集结/索敌、避矿 rally；队列 cap 随重工、rich_spend 续产。
- [ ] 防守体系温和实现：电力余量（当前 cap150）/电厂分散、reserve 车辆留家、援军集结门槛、分基地跟进建造锚点——fix6 全包变差已回退，原则记 AI-DESIGN，待单项消融。
- [x] 建造场上限按地图跨度（2/3），钱转兵。
- [ ] 苏军构成（V3 比例/Apoc 门槛）、桥修触发（工程师门槛/距离/重试）单项消融——合并试改变差已回退，待逐项验证。
- [ ] 危机转移目的地与分基地/友军基地最小距离（两基地挨一起）。
- [x] 中文调试日志（阵营/模式/钱/兵力/建造场/转移/展开重试/波次/威胁，每3000帧）。
- [ ] 后期经济吞吐（credits 仍堆）、多兵种支援臂协调、4v4 赢冷酷。
- [ ] trainer、诊断叠层、品牌美术、Linux/Android 验证、存档回放与 LAN 双开实测。

- 2026-12-28 defense/playtest round (feature/defense-power):
  reserve vehicles, expansion anchor, shipyard open-water, bridge
  repair, harvester intel ore, idle engage, MCV deploy speed, scout
  extension, no-refinery stall breaker, micro ops gate. Next:
  recovery/situation utility, wave local-force judgment + interior
  dive guard, ally aid speed grouping, power late-game variant,
  water connectivity, intel memory/inference.

- 2026-12-28 stage2+3 (feature/defense-power): naval chain
  actually triggers (late shipyard gate, open-water placement,
  fleet cap), crisis rebuild single-deep queue fixes the
  disadvantage-loop production switching, no-escort no-pack,
  deploy scatter deadline, intel ore-penalty decay. Bridge
  repair any-neutral kept after hut/tech-only ablations;
  rescout and stable-intel variants reverted. Death1 49757,
  amazon1/7 and BayOPigs survive with shipyard+sorties (BENCH).

- 2026-12-28 stage4+5 (feature/defense-power): wave local odds,
  defend-light recall, Soviet V3/Apoc money gates removed;
  Death1 53815, amazon1/7 survive 40000 (BENCH).
- 2026-12-28 stage6 (feature/defense-power): active human house
  exempt from interface hold (patrol stop-twist), fingerprint
  v2 -> v3, default-off flat120 hash unchanged (BENCH).
- 2026-12-28 stage7 final test (feature/defense-power, not
  merged): 1v1 amazon seed1 vs Brutal Soviet defeated 35920 /
  Yuri alive 40000 / Allied defeated 26905; vs VERA AI defeated
  19599; 4v4 Death vs Brutal seed1 last 53815, seed7 33404;
  audit zero, stopped=no, ops_max <= 431173. Deploy smoke
  amazon 3000 ok, wasm f97b672b identical in three places,
  vera20k.exe 994e2d88. Next: Logan merge decision + playtest
  (stage6 patrol, fingerprint v3 LAN/save), 4v4 Brutal win and
  Soviet/Allied 1v1 Brutal survival remain open (BENCH stage7).

- Soviet/Allied 1v1 Brutal (2026-12-28): Soviet alive 40000 via
  earlier Soviet engineer gate; Allied still defeated 26905
  (base wiped with credits unspent, crisis read 0 -- needs
  defense/crisis sensing work, not parameter tuning; 18 ablations
  recorded in BENCH). Playtest queue: ore-field/refinery blocking
  by own+ally units (rally anti-refinery ablated harmful, needs
  ally negotiation/yield micro), bridge repair on-map engineer,
  scout reissue/dog priority, shipyard open-water stricter gate,
  crate radius, neutral capture army gate, base pack-up frequency,
  bot-to-bot congestion negotiation (yield/divert/bridge).
- Allied crisis perception (2026-12-28, feature/allied-crisis):
  probe proved enemy_power 0 was sight-radius contact + cost-
  power mispricing (19 conscripts power19 killing a building;
  3 Apocs 44-59 vs inflated defense 133-147), intel memory
  never established, scan never truncated. Kept Allied-only
  yard-local building-damage loss-rate relocation trigger
  (loss900 >= 80 + enemy present, cooldown bypass, counters
  dmg_trig 2): Allied Brutal 26905 -> 27053, spent 32016 ->
  46838, still defeated -- survival target missed, army
  composition/lab access is the next lever, not crisis
  sensing. Soviet/Yuri/amazon-normal baseline-identical;
  Death1 limbo same, Death7 37521 (baseline 38270). Next:
  Allied lab/Prism-Mirage access after relocation, dest
  deployability on unseen ground, zombie-seat recovery.

- 2026-12-28 congestion-negotiation: bridge hut-priority repair + urgent dispatch + MCV unstick kept; wave staging / ore-clear churn / rally avoid-scoring / support-back ablated out. Left: ally negotiation protocol (no shared-state surface), one-base-per-area, defense safety scaling, AA troop floor, navy usage, GI deploy probe, rally bridge/ore avoidance.


- 2026-12-28 ally-negotiation: append-only host intent
  property `IronMarshalAllyIntent` (ally-only read, 900f
  expiry, not saved/hashed) + bot publish/read, rally yield
  scoring, joint-wave counter. Assist-wave ordering ablated
  harmful and removed. Death1 60000 two seats alive vs limbo
  baseline, Death7/1v1/amazon baseline-identical. Left:
  yield trigger proof in playtest, chokepoint kind3 use,
  one-base-per-area, defense safety scaling, AA troop floor,
  navy usage, GI deploy probe.

- 2026-12-28 base-region-aa + diagnostic overlay: one base
  per area (>=24 cells from every yard, crisis exempt),
  defense safety tiers (frontier 8 / contested 4 / safe 2,
  inland surplus to war factories), AA floor weak form
  (hoard-cap bypass only; pipeline accounting, IFV cap, gun
  cap1 and Yuri table change all ablated harmful and
  reverted, BENCH). Sov b18->b23, amz7 b27->b29, Death1 60000
  two alive kept, Death7 31640->34036, Allied still 27653.
  Diagnostic overlay: `IronMarshalDiag` append-only markers,
  I toggle / U cycle publishing bot seats only, rings/arrows/
  ASCII labels, default off, not saved/hashed. Left: Allied
  survival, AA floor stronger form, Yuri YGAT/DISC names,
  navy usage, GI deploy probe, overlay playtest visual check.

- Allied lab (2026-12-28): crisis rebuild restores radar->lab for Allied; prism/mirage money gates zero. Allied brutal 27653->29447, lab still not standing; placement/survival next.

- Lab-survival round (2026-12-28): Allied brutal 29447 ->
  37217 via bridge-hut repair memory + neutral capture
  extension + MCV fast unstick; Death1 60000 two alive kept.
  Lab still never stands (relocation timing), scout/wave/idle
  variants ablated harmful and left off. Next: lab placement
  protection across relocation, Allied composition.

- Relocation timing (2026-12-28): Allied lab-in-queue pack
  delay (yard_hp>=70, <3600f since lab queue, not doomed/air).
  Allied brutal defeated 37217 -> alive 40000 limbo b0, lab
  stands before pack; cap-3 identical, anti-pingpong dest
  35550 and extended delay 33316 ablated harmful/off. Sov/Yur/
  amazon/Death baseline-identical. Left: limbo-grade Allied
  survival, Prism/Mirage production, zombie recovery.

- Zombie recovery (2026-12-28): no-yard/no-MCV seats keep
  training/strategizing from surviving factories, replacement
  MCV first when war+depot survive. Death7 31606 -> 42174,
  Death1 59797 (baseline 60000 limbo), Allied still limbo b0
  (depot never stands, no MCV route; depot rebuild-order and
  post-lab composition variants ablated harmful/inert, off).
  Left: Allied depot/MCV insurance, Prism/Mirage, 4v4 win.

- Rules table + depot insurance (2026-12-28): prerequisite graph
  in decision.rs + docs/ironmarshal/RULES.md (Logan's rule list:
  buildings/units/decision prerequisites, decision-death list);
  build-order rule redirect to deepest missing prerequisite
  (0 bench triggers); depot insurance after lab standing in
  crisis rebuild (early depot ablated catastrophic 23281,
  depot-before-lab 33399). Allied depot stands, zombie MCV
  queues, war dies before completion -- still limbo b0.
  Sov/amazon baseline-identical, Death1 58367 / Death7 40717.
  Left: MCV completion, redirect trigger, Prism/Mirage, 4v4 win.

- MCV completion (2026-12-28): MCV queue priority (burst cancel
  + queue freeze), Allied insurance MCV before yard loss,
  war-factory guard/repair. Allied still limbo b0 spent62389;
  fund-by-selling 31933, depot preempt 32454, forced third pack
  (functional base at 30000, then defeated ~33k) all ablated
  harmful/off. Sov/Yuri/amazon baseline-identical, Death1
  58373 / Death7 42030. Left: Allied functional survival
  (third-site holding / MCV build window), Prism/Mirage, 4v4 win.

- Third-site (2026-12-28, feature/third-site): solo Allied relocation cap4 + anti-pingpong + fourth-dest peak>=60 + defense-first rebuild + wave hold; forced pack ablated (limbo -> defeated 35735); Allied still limbo, functional survival open.

- Comprehensive plan (2026-12-29): docs/ironmarshal/AI/PLAN.md
  phases 1-5 from SIMPLE_SUGGEST/Analysis. Phase 1 done
  (A1 lab-gated pick_vehicle fallthrough + pipeline, B1
  defense radar prereq, counters). Next phase 2 MCV/depot
  dead chains, phase 3 enemy memory table (4v4 lever).

- 2026-12-29 阶段二 MCV/depot 死链+重建前置全覆盖
  (feature/stage2-mcv)：验收基线逐项相同，阶段三敌情
  记忆表为下一杠杆。
- 2026-12-29 阶段三触发审计+敌情记忆 (feature/stage3-intel)：
  六条试玩问题门挡计数定位（修桥/中立主卡无工程师、进攻主卡
  主力核心门、干站 mission 过滤）；24 槽敌情记忆真实被读
  (MEM_USED 12/17)；Death1 基线相同、Death7 40391->47471、
  盟军 limbo->38501 败回归如实记。下一阶段四规则核实。
- 2026-12-29 工程师可用性链 (feature/engineer-chain)：修桥/中立
  主卡无在图工程师定位；补位工程师优先排队（单席盟军限定，
  常备2+冷却1500）使盟军1v1冷酷 38501败->存活40000（终局
  仅1栋实验室）；低门槛/任务预留消融有害关；团队席链有害
  （Death1 55516->47419 计数器/ops轨迹偏移如实记），团队席
  工程师可用性与尤里工程师永不排队遗留。下一阶段四规则核实。
- 2026-12-29 stage4 rules audit (feature/stage4-rules): type-name
  probe found TANYA/DISC/BOOMER/MAGNET dead slots, fixed to
  TANY/DISK/BSUB/TELE, Yuri anti_air empty, V3 prereq radar;
  s4 counters in status line; Allied brutal b1->b2, Death1
  47419->51742, amazon/Death7 identical. Next stage5.
- 2026-12-29 team-seat engineer (feature/team-engineer): team
  seats already queue 5-6 engineers/seat, availability lost to
  far dispatch deaths; total-queued cap 3 retained (Death1
  51742->56317, Death7 identical), cap2/dispatch ops-stopped
  red, want2 29884, priority 41071 task_b24 spam rejected.
  Solo/amazon baseline-identical. Next stage5.

- Stage 5 (2026-12-29): navy use + support standoff retained;
  GI deploy off after ablation; rendering remains last.
- 2026-12-29 4v4 Brutal push (feature/4v4-brutal): diagnosis
  spent 58-89k vs 136-185k, enemy buildings_lost ~0, SW never
  queues, zombie seats depot 0, expansion never queues.
  Six team-gated ablations all rejected/inert (SW early
  39683, depot/expand identical, hard params Death7 37609,
  aid big 50443/32842, wave hold 35765/31982); switches OFF.
  4v4 still not won; gap is economy throughput, not one gate.

- Rush economy (2026-12-29): lean defense + harvester caps retained; Yuri slave cap / thief / disc unverified or harmful in team seats; 4v4 Brutal still open, rendering last.

- M2 diagnostic overlay (2026-12-30, feature/m2-diagnostic-overlay):
  cheat panel gains a Diagnostics tab (6th tab) with toggle cards for
  all seven dev overlays and a bot-seat cycle button (U's work);
  new congestion heat overlay (G: live A* density snapshot green->red,
  faction view adds magenta enemy-contact stamps) and bridge lock
  status overlay (D: locked direction blue/orange, draining red,
  contested/suspended purple, cyan exit corridor, W+/- waiter counts);
  per-unit route display is the existing O foot-path overlay (numbered
  polyline, magenta next step, yellow arrival), surfaced on the tab
  with a hint. Read-only sim accessors (CongestionField diagnostics,
  BridgeLockState::segment_views, Simulation::congestion_state pub);
  overlays default off, no sim/save/hash change. 14 language files
  carry the new panel strings.
