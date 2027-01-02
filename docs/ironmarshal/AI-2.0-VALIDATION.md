# IronMarshal AI 2.x — 第一阶段验收

**结论：重构后的行为通过验收；没有新增对局胜场，原有胜局全部复现。**

## 可重复的输入

- 行为基线：`d9f3c16099`，旧 Bot Wasm `a32685a61bd7101e85e3bd81907b781a8eca90ce38b9e28db995144351ef81ed`。
- 新架构 Wasm SHA-256：`e13450f1c4c74d25e9048798c15d6a4e9786870004ad347434fa54db2bd3bb8b`，34,940 字节。使用原来的独立 crate 编译配置和锁定 SDK。
- 同一个 `sim-bench` 引擎构建；零售数据 `WESTWOOD/RA2YR`，未开启寻路增强。单人 2 个工作线程，团队 4 个；团队 Bot 1–4 席、冷酷 5–8 席，分组 `1,1,1,1,2,2,2,2`。
- `cargo check --target wasm32-unknown-unknown --locked --offline` 和发布配置的 Wasm 构建通过。用 `rustc --edition=2024 --test src/policy.rs` 运行纯策略单测，3 项通过。原 crate 的宿主 `cargo test` 缺 Wasm 导入符号，未把宿主假实现当作替代验收。

## 对局对照

标准 11 局：Amazon seed 1 的 `sov-brutal`、显式 America/Russia 和 Yuri/Russia 的冷酷对局；Amazon 普通难度 seeds 1/7/13；同图 `cut65`（削减对手 65%，单列作试金石）；Death seeds 1/7、PowdrKeg seed 1、Roulette seed 1 的 4v4 冷酷。

| 验收项 | 旧版 → 新版 |
|---|---|
| 标准矩阵 | 6/11 胜 → 6/11 胜；11 局结束帧和每个计算机席位的完整终局统计一致 |
| 额外保留胜局 | 8/8 → 8/8；苏联镜像、盟军 Carville/Roulette、尤里 Arena/Carville/Kaliforn 和两个留出的胜场种子 |
| 4v4 Roulette | 43,546 帧，4 席全存活，4 个冷酷全灭；与旧版逐项相同 |
| 算力与公平 | 19 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；最高 319,928 / 500,000（同面板旧版 323,638） |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=cd280674714a981d` |
| 同 Wasm 回放/续跑 | Amazon seed 1，3000 帧检查点 + 1500 帧续跑，与 4500 帧不间断运行终值均为 `2ffb9e19197e9ee2`；使用了 1/2/4 线程，回放逐帧验证通过 |

本轮复测的是固定标准矩阵和八个已知胜场，而非重新跑完整 40 局扩展面板。没有运行真实 LAN 对战，也不声称跨 Wasm 版本可互换存档。Amazon 盟军和尤里 1v1，以及 Death、PowdrKeg 团队对局，仍是待攻克的场景。

本机原始日志在主 checkout 的忽略目录 `target/brutal-lab/`，前缀 `im-architecture0-std`、`im-architecture0-wins`、`im-replay-*`；旧对局数字和历史消融见归档中的 [BENCH](Achieve/BENCH.md)。

## 第二阶段验收（2026-12-31）

**结论：可见扫描与目标选择重写、守家调整、护矿小队任务生命周期接入后，标准矩阵胜局保持 6/11；尤里冷酷、Death seed 1、PowdrKeg 从败局变为 60,000 帧平局，amz13 从平局变为胜局，Roulette 4v4 胜局保留（38,828 帧）；Death seed 7 由平局退为 45,552 帧败局，是需要后续补回的一项。**

- 代码：`feature/ai-2x-next`，`67a3a437f5`（前一提交 `d872643a6d` 修复扫描 ops 回归）；引擎仍为合并上游后的 `3400e9e562`，未改引擎、SDK 或零售数据。
- Wasm SHA-256：`150649cd9cdef6eba116fdfee4f316d22985a5051f6a5b7f298973c33e763f17`。
- 纯单测：`rustc --edition=2024 --test src/world_model/estimator.rs`，6 项通过（单趟 upsert 与原语义一致）。
- 对照基线为上一提交 `d872643a6d`（Wasm `23d2dd8f0f4f58e42aab1712a40f94bd9f486c9675fa5480fccec5df6cf5728d`）；1v1 苏/盟普通种子在 `d872643a6d` 上未重跑，取合并引擎上的 main 构建（`53490d01…`）同值。

| 验收项 | 旧版 → 新版 |
|---|---|
| sov-brutal | WIN 34,947 → WIN 36,332 |
| all-brutal | LOSS 28,493 → LOSS 34,344（多存活 5,851 帧） |
| yuri-brutal | LOSS 30,803 → DRAW 40,000 |
| amz1 / amz7 | WIN 31,752 / 31,760 → WIN 34,145 / 32,043 |
| amz13 | DRAW 40,000 → WIN 37,950 |
| cut65 | WIN 39,550 → WIN 38,791 |
| death1 (4v4) | LOSS 44,750 → DRAW 60,000（4/4 存活，4/4 冷酷存活） |
| death7 (4v4) | DRAW 60,000（4/4 对 4/4）→ LOSS 45,552（退步，保留记录） |
| powdrkeg (4v4) | LOSS 52,747 → DRAW 60,000（4/4 存活，3/4 冷酷存活） |
| roulette (4v4) | WIN 43,546 → WIN 38,828（4/4 存活，4/4 冷酷全灭） |
| 算力与公平 | 11 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；最高 333,749 / 500,000（低于 400,000 验证预算） |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=d1d94e344859438c`（合并引擎基线；合并前的 `cd280674714a981d` 由上游 110 个提交改变，本分支未改引擎） |

### 本阶段机制

- 可见扫描改为按敌方房舍（`Find::houses` 关系查询）轮流翻页的 `owned_by` 查询，避免全局查询走到弹药/投射物；候选属性用批量 `get_many` 读取；用显示层 `Layer >= Air` 识别基洛夫（类别仍是 Vehicle）。
- 扫描顺带维护：可见敌建筑前 8 名缓存（供 `kd_pick_enemy_building` 直接选择，不再跑世界查询）、矿石点附近可见地面袭扰（供护矿小队）、只在 50 格内写入的只读接触估计（`estimator`，当前不参与决策）。
- 守家：对可见空中峰值下达防空集火（300 帧冷却）；地面集结只召回 30 格内的己方单位，远处正在作战的单位保留原命令；VEHICLE2 纳入守家。
- `operations/squad.rs`：护矿任务生命周期 Idle → Active → Idle；最多 2 个最近战斗单位，预备队要求 `RESERVE_MIN=4` 加护卫本身；清场 180 帧、单位全灭或 2,400 帧超时释放；300 帧派发冷却。
- 扫描前检查当前访问剩余预算（`budget_left() > 380_000` 才扫描），并用局部类型缓存消除逐建筑权重/成本循环；这些是 ops 从 473k+ 降到 333k 上限的关键。

原始日志在 `target/ai2x-lab/final1/`（标准矩阵与 flat120）、`exp19`/`exp25`–`exp28`（对照与消融）。Death7 退步的消融见 `bis-noescort`（去掉护矿后 Death7 回到 60,000 帧平局 2/4 对 2/4，但 Roulette 有 2/4 席阵亡）与 `escX`/`escY`（收紧派发条件会丢掉尤里平局）。

## 第三阶段验收（2026-12-31 试玩反馈修复）

**结论：** 现役路径的护矿小队、守家响应、MCV 部署与矿车卡桥修复后，标准矩阵 1v1 全部不劣于第二阶段（all 由败转 40,000 平局，sov/amz1/amz7/amz13/cut65 胜局保留，yuri 平局），Death 两局回到/保持 60,000 平局（death7 由败转平、3/4 存活），但 4v4 的 roulette 与 powdrkeg 退步（roulette 由胜转败、powdrkeg 由平转败）。更激进的拟人化扩展（危机搬家、开局跑图 opening、闲置集结 idle_regroup、向迷雾推进、全阵营侦察犬、矿车 idle/卡死重派、守家阈值下调+峰值集结）均已实现但默认关闭，逐项消融显示它们会让 4v4 或 1v1 标准矩阵退步。

- 代码：`feature/ai-2x-playtest`，引擎仍为合并上游后的 `3400e9e562`，未改引擎、SDK 或零售数据。
- Wasm SHA-256：`14b0e93bc5842b93255ed6e6112e6572c21b8e20c28843cdc049f4827f50399c`。
- 对照基线为第二阶段 `150649cd9cdef6eba116fdfee4f316d22985a5051f6a5b7f298973c33e763f17`（`final1` 日志）。

| 验收项 | 第二阶段 → 本阶段 |
|---|---|
| sov-brutal | WIN 36,332 → WIN 32,558 |
| all-brutal | LOSS 34,344 → DRAW 40,000（1/1 对 1/1） |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 34,145 / 32,043 / 37,950 → WIN 35,919 / 33,202 / 35,481 |
| cut65 | WIN 38,791 → WIN 39,629 |
| death1 (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4) |
| death7 (4v4) | LOSS 45,552 → DRAW 60,000 (3/4 对 4/4) |
| powdrkeg (4v4) | DRAW 60,000 (4/4 对 3/4) → LOSS 37,148（退步，记录） |
| roulette (4v4) | WIN 38,828 (4/4 对 0/4) → LOSS 44,592（退步，记录） |
| 算力与公平 | 11 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；ops 最高 344,283 / 500,000（低于 400,000 验证预算） |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=d1d94e344859438c`（引擎未改） |

### 本阶段机制（默认开启）

- **护矿小队**（`operations/squad.rs`）：派发冷却 300 → 150 帧；守点从「矿点格」改为「矿点朝可见敌人方向 2–6 格的拦截点」（无可见敌人时朝基地方向 4 格），不再把护卫 attack-move 到矿车/精炼厂格上；任务释放时存活护卫 attack-move 回基地，离开矿田；矿点在基地 15 格内（安全腹地）时优先选防空单位（苏 HTK、盟 FV+GGI、尤里 YTNK），没有防空再退回最近战斗单位。
- **守家**（`tactical/defense.rs`，`KD_DEF_PROMPT`）：地面威胁阈值 4 → 2，召回冷却 450 → 360；集结目标改为最强可见敌人（30 格内且距基地 ≤14 格时直接 attack-move 其所在格，否则回基地格），不再把整支军队堆到基地格/窄口；已在 `Mission::Attack` 的单位不再被重新下令（不打断交火、不让炮塔来回摆）；防空集火保留。
- **MCV 部署**（`operations/deploy.rs`、`operations/recovery.rs`）：部署前等待 MCV 停下（`Moving=0`，同一格卡住 300 帧则强制继续），修复危机搬家后 MCV 一直在移动、deploy 一直被引擎拒绝（尤里 7800 帧拒部署）；连续 12 次拒部署后走回旧基地格（已知可建地）；无基地时护卫改为 8 格环保护 MCV 而不是站到 MCV 格上（站上去会堵死部署足迹）；`Recover` 分支先 `relocate_move()` 再 `kd_no_yard_recovery`；危机打包流程（`relocation_step`）与 `crisis` 接线保留在开关后面。
- **矿车卡桥**（`economy/legacy.rs` `kd_harvester_bridge`，`KD_HARV_BRIDGE_ON`）：矿车在桥上同一格 ≥300 帧 → 驶回精炼厂/基地方向脱困（单辆矿车卡桥达不到 `congestion_adjust` 的 6 辆阈值）；`harvester_care` 里「威胁矿车拉走前 4 个单位去 guard」分支删除（每 600 帧把前排坦克拖走，Death1 每席 6–10 次）。
- **可见扫描候选上限** 256 → 160：4v4 扫描 ops 约 280–340k → ~190–210k，守家扫描预算门槛保持 380k。

### 默认关闭的扩展与消融（Death1 4v4，基线 60,000 帧平局 4/4 对 4/4）

| 开关（默认值） | 作用 | 开启后 Death1 / 其它 |
|---|---|---|
| `KD_CRISIS_ON`（false，`runtime/mod.rs`） | 危机打包搬家（`crisis` 非 ETA 触发 + `relocate_move`） | LOSS 32,901；主动 ETA 触发在 6,466 帧就打包满血基地，4 席全灭于 27,430 |
| `KD_OPENING_ON`（false） | `opening()` 开局跑图/箱子/中立建筑/驻守 | LOSS 36,119（杀 2/4 AI 但 4 席全灭） |
| `KD_HARVEST_ON`（false） | `harvester_care` 闲置/卡死矿车重派 | LOSS 30,250 |
| `KD_IDLE_ON` / `KD_SCOUT_ALL`（false） | `idle_regroup` 闲置集结 + 全阵营侦察犬 | LOSS 29,640 |
| `KD_STUCK_RELEASE_ON` / `KD_READY_FILTER_ON` / `KD_PUSH_EXPLORE_ON`（false，`tactical/strike.rs`） | 卡住 450 帧释放 Stop、波次只选空闲坦克、无可见敌建筑时向公共起点推进 | 与关闭同帧（48,470 / 43,176 / 48,470）；`KD_LAST_ENEMY_BLD` 记忆保持不过期（基线行为） |
| `KD_DEF_PROMPT` 的调参对照（最终为 true：2/360/14 格） | 阈值 1 + 240 冷却 + 峰值追击 | sov DRAW、death1 LOSS 41,835；关闭（基线守家）时 sov DRAW、roulette DRAW(4/4 对 1/4)、powdrkeg LOSS、death1 DRAW |

另外：把守家扫描挪到 tick 顶部（每次 45 帧必扫）、把扫描预算门槛提高到 450k、或把油井/侦察犬/空袭相位改到 30/60/240 模 300，都会让 Death1 从 60,000 平局变成 ~43,176–48,470 败局或让 sov/yuri 退步，因此相位与扫描位置保持基线不变（`target/ai2x-lab/z0`–`z3`、`x0`–`x3`、`y0`–`y2`、`w1`–`w4`、`p14`–`p19` 日志）。

试玩反馈中「坦克原地抖动、炮塔左右摆」没有找到可复现的引擎或 Bot 复现用例：现役路径里坦克的远距离命令只有对可见敌建筑的 Attack 与对最近敌基地格的 attack-move；默认关闭的 `KD_STUCK_RELEASE_ON` 就是针对「Attack 目标不可达、原地不动 450 帧」的看门狗。如果实机仍出现，需要一份带地图和大概时间的回放/日志来定位是寻路还是命令反复重发。

## 第四阶段验收（2026-12-31 决策修复）

**结论：** 修复现役决策链路后，标准矩阵全面优于第三阶段：1v1 胜局全部提前，4v4 death1 由 60,000 帧平局变为 **WIN 59,288**（4/4 存活、4/4 冷酷全灭），roulette 由 LOSS 44,592 变为 **WIN 58,985**，powdrkeg 由 LOSS 37,148 变为 DRAW 60,000，death7 保持 DRAW 60,000（2/4 存活）。

- 代码：`feature/ai-2x-decisions`，引擎仍为 `3400e9e562`，未改引擎、SDK 或零售数据。
- Wasm SHA-256：`42d65aee51c1c0d966b3329b794bb4c334646d15b22d18853bd12d8d97cfb1d0`（45,029 字节）。
- 纯单测：`rustc --edition=2024 --test src/policy.rs`，3 项通过。
- 对照基线为第三阶段 `14b0e93bc5842b93255ed6e6112e6572c21b8e20c28843cdc049f4827f50399c`（`p15`/`p16`/`p16b` 日志）。

| 验收项 | 第三阶段 → 本阶段 |
|---|---|
| sov-brutal | WIN 32,558 → WIN 27,233 |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 35,919 / 33,202 / 35,481 → WIN 32,325 / 21,348 / 25,028 |
| cut65 | WIN 39,629 → WIN 28,289 |
| death1 (4v4) | DRAW 60,000 (4/4 对 4/4) → **WIN 59,288 (4/4 对 0/4)** |
| death7 (4v4) | DRAW 60,000 (3/4 对 4/4) → DRAW 60,000 (2/4 对 4/4) |
| powdrkeg (4v4) | LOSS 37,148 → DRAW 60,000 (1/4 对 4/4) |
| roulette (4v4) | LOSS 44,592 → **WIN 58,985 (4/4 对 0/4)** |
| 算力与公平 | 11 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；ops 最高 357,372 / 500,000（低于 400,000 验证预算） |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=d1d94e344859438c`（引擎未改） |

### 本阶段机制（默认开启）

- **苏军兵营取成品**（`runtime/mod.rs`、`economy/production.rs` `kd_take_infantry`）：现役调度只给非苏军取兵营成品，苏军第一只狗造好后永久卡在 ready（进度 54%），全程 0 工程师、0 侦察狗、从不占油井。苏军分支每访问取一次成品后，苏军造 3 工程师占油井（amz1 占 4 座、资金从长期 <100 变为 2000+）。
- **尤里 SMIN 总数 3**（`economy/production.rs`）：旧规则只在精炼厂 <3 时补 SMIN，5 座精炼厂只有 1 辆 SMIN、资金长期 0–28；改为总共 3 辆 SMIN（SMIN 部署后本身计入 YAREFN，按 3/精炼厂会造到 10 辆、death1 反而 39,275 败）。
- **苏军兵种顺序**（`economy/production.rs`）：主战坦克 8 辆 → 防空车 2 辆 → 基洛夫（上限 24）→ 余量转坦克。旧顺序基洛夫解锁后只造基洛夫+矿车，坦克和防空永不再补（地面归零，`HTK` 仅在解锁前偶然出 1 辆）。
- **地面波次门槛对齐产能**（`tactical/strike.rs`）：苏/尤里 `tn >= 8`（旧 14 永远达不到），尤里主战坦克目标 5→8；盟军保持 `v2_n >= 6 || tn >= 14`（降到 12 会让 all 从平局变 33,255 败局）。
- **向迷雾推进与目标记忆过期**（`tactical/strike.rs`）：`KD_PUSH_EXPLORE_ON=true`；无可见敌建筑时 `push_cell` 用 `scout_target` 保持一个公共起点航点直到到达/超时（不再原地发呆或每 300 帧换目标），记忆的敌方建筑格 9,000 帧未刷新则视为过期改去航点探测；已在途的 AttackMove/Move 单位不重复下令。
- **扫描近点优先**（`world_model/intel.rs`）：先用 `visible_enemies(me()).near(yard_cell, 45*256)` 收集近基地敌人，再用开放寻址表去重后由房舍分页补足 160 候选；避免侦察视野把远处敌人塞满候选、`THREAT_NEAR` 漏报导致守家不响应。

### 默认关闭与消融（本阶段）

| 开关（默认值） | 作用 | 开启后 |
|---|---|---|
| `KD_SCOUT_DOGS`（0） | 苏军侦察狗数量 | 6 只：death1 LOSS 36,140；2 只：death1 DRAW 4/4 对 4/4（无狗 4/4 对 2/4）；只造不派：DRAW 2/4 存活 |
| `KD_SCOUT_ALL`（false，`runtime/mod.rs`） | 盟军/尤里狗也去航点侦察 | all LOSS 19,606、yuri LOSS 28,807（均从 40,000 平局退步） |
| `KD_AIR_HOME_GUARD`（0，`tactical/strike.rs`） | 基洛夫出击时留 2 架守家 | 与 6 狗同开时 death1 LOSS 35,458，未采用 |
| `KD_TAKE_SOV_INF` / `KD_YURI_HARV` / `KD_SOV_TRAIN_ORDER` / `KD_WAVE_MIN_ON`（均 true） | 本阶段修复的消融开关 | 见 `target/ai2x-lab/b1`、`c1`–`c3`、`d1`–`d2`、`e1`–`e2`、`g1`–`g3`、`h1`、`j1`、`k1`–`k2`、`m1` 日志 |

侦察改由部队推进承担（基洛夫/地面波次向公共起点攻击移动，顺带探雾），专门造狗侦察在当前 1v1 和 4v4 都退步，因此默认关闭；第三阶段关闭的危机搬家、开局跑图、闲置集结、矿车重派等开关保持不变。

## 第五阶段验收（2026-12-31 拟人化开局与经济管理）

**结论：** 按试玩建议完整实现了拟人化开局（电厂 → 兵营 → 侦察狗在精炼厂建造期间探雾 → 再转军队或战争工厂）、按附近矿田决定精炼厂数量、每精炼厂最多 4 辆矿车、矿车不足时建精炼厂再卖掉、尤里精炼厂兼作矿车（SMIN）统计。逐项消融显示：兵营优先开局、开局侦察狗、矿田精炼厂上限、尤里上限每一项都会让标准矩阵至少一格退步（PowDrKeg 由平转败或 Death1 由胜转平），因此这些机制以默认关闭的开关交付并保留完整消融记录；默认开启的只有不改变矩阵的硬约束与兜底——每精炼厂 4 辆矿车硬上限，以及精炼厂数量达标而矿车低于战争工厂目标时「建造临时精炼厂 → 免费矿车出生 → 立刻卖掉」的兜底。默认构建在 11 格标准矩阵与 flat120 上逐格复现第四阶段结果（行为等价，`resell=0`）。

- 代码：`feature/ai-2x-eco`，引擎仍为 `3400e9e562`，未改引擎、SDK 或零售数据。
- Wasm SHA-256：`6455e44d788b8509c37ed53fc258476267a5ee7b4b67f9cc1230d82ab21b2290`（46,169 字节）。
- 纯单测：`rustc --edition=2024 --test src/policy.rs`，3 项通过。
- 对照基线为第四阶段 `42d65aee51c1c0d966b3329b794bb4c334646d15b22d18853bd12d8d97cfb1d0`（`k2` 日志）；本阶段最终矩阵在 `r6` 日志。

| 验收项 | 第四阶段 → 本阶段 |
|---|---|
| sov-brutal | WIN 27,233 → WIN 27,233 |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 32,325 / 21,348 / 25,028 → WIN 32,325 / 21,348 / 25,028 |
| cut65 | WIN 28,289 → WIN 28,289 |
| death1 (4v4) | WIN 59,288 (4/4 对 0/4) → WIN 59,288 (4/4 对 0/4) |
| death7 (4v4) | DRAW 60,000 (2/4 对 4/4) → DRAW 60,000 (2/4 对 4/4) |
| powdrkeg (4v4) | DRAW 60,000 (1/4 对 4/4) → DRAW 60,000 (1/4 对 4/4) |
| roulette (4v4) | WIN 58,985 (4/4 对 0/4) → WIN 58,985 (4/4 对 0/4) |
| 算力与公平 | 11 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；ops 最高 357,374 / 500,000（低于 400,000 验证预算）；11 局 `resell=0` |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=d1d94e344859438c`（引擎未改） |

### 本阶段机制（默认开启）

- **每精炼厂 4 辆矿车硬上限**（`economy/production.rs` `KD_ECO_HARV_PER_REF=4`）：有精炼厂时矿车目标不得超过 `精炼厂数 × 4`；无精炼厂时保留旧上限 3（若直接写 `精炼厂数 × 4`，开局 0 精炼厂会把盟军/尤里矿车上限压成 0，Death1 由胜变平 `rAN`，改为 `if refs > 0 { refs*4 } else { 3 }` 后恢复 WIN 59,288 `rAO`）。`kd_ref_count()` 统计常驻精炼厂时排除临时转卖厂。
- **精炼厂不足时的建卖兜底**（`KD_ECO_RESELL_ON=true`）：主建造队列空闲 ≥240 帧、资金 ≥2,000、精炼厂数量已达目标（未开矿田上限时苏 6 / 盟 5，尤里不参与）、矿车低于战争工厂目标（3/精炼厂，`max_h = 精炼厂数 × 4` 上限 16）时，在基地旁排一座临时精炼厂（`place_ex(REFINERY, yard, true)` 不锚定矿田），等免费矿车出生后立即卖掉；若 900 帧未确认或放置失败则复位。标准矩阵 11 格均未触发；开启矿田上限的 Death7 消融（`rX`）中按设计反复触发：23,746 帧排队（harv 11）→ 25,051 帧卖掉（harv 13）→ 25,111/27,271 → 28,216/29,806 → 30,796/35,131。
- **尤里矿厂合一统计**（`kd_yuri_mines()`）：YAREFN 精炼厂 + 常驻 SMIN + 在造 SMIN/精炼厂，仅在 `KD_ECO_YURI_CAP` 开启时用于上限判断。

### 默认关闭的机制与消融

| 开关（默认值） | 作用 | 开启后消融结果 |
|---|---|---|
| `KD_OPEN_BAR_FIRST`（false） | 电厂 → 兵营 → 精炼厂（仅苏/尤里；盟军保持精炼厂优先，盟军兵营优先会让 all 由 40,000 平局转败 `rD`） | 仅苏军：PowDrKeg DRAW 1/4 → LOSS 28,463（`rAI`）；苏+尤里：PowDrKeg LOSS 53,027（`rZ`）；苏+尤里+单狗：Death1 WIN 55,861（`rQ`） |
| `KD_SCOUT_DOGS`（0）、`KD_DOG_FROM`（0）、`KD_DOG_UNTIL`（6000） | 苏军开局单只侦察狗：兵营出狗后指定一只（`KD_SCOUT_DOG_HANDLE`）走公共航点，其余守家（盟/尤里守家狗保留） | 单狗（基线顺序+上限）：PowDrKeg DRAW 1/4 → LOSS 44,018（`rAB`）；只造不派 LOSS 43,789（`rAF`）；延迟到 8,000 帧 LOSS 27,035（`rAK`）；Death1 单狗 WIN 59,288 → DRAW 4/4（第四阶段记录） |
| `KD_ECO_REF_CAP_ON`（false）、`KD_ECO_ORE_CELLS_PER_REF`（25）、`KD_ECO_ORE_RADIUS`（28）、`KD_ECO_REF_CAP_MAX`（5） | 早期（2,400–15,000 帧，每 3,000 帧）扫描基地 28 格内已见矿格数，按每 25 格 1 座（向上取整，1–5）锁定精炼厂上限 | 单独开（基线顺序+建卖）：Death1 WIN 59,288 → DRAW 4/4 对 2/4、PowDrKeg DRAW 1/4（`rAP`）；与兵营优先+单狗同开（`rW`/`rX`/`rAQ`）：1v1 sov 23,395、amz1 27,668、cut65 27,032 更快，amz7 23,438、amz13 25,669 稍慢（基线 27,233 / 32,325 / 28,289 / 21,348 / 25,028），Death7 DRAW 4/4 对 1/4（基线 2/4 对 4/4），roulette WIN 46,619（基线 58,985），但 Death1 DRAW 4/4 对 2/4（`rAQ`）、**PowDrKeg LOSS 34,159（基线 DRAW 1/4，唯一退步格）** |
| `KD_ECO_YURI_CAP`（false） | 把尤里 YAREFN+SMIN 计入矿田上限 | 上限 4：Death1 LOSS 41,416（`rT`）；上限 6：Death1 LOSS 54,165、yuri 1v1 DRAW 40,000 → LOSS 36,270（`rAL`）；保留第四阶段 3 SMIN + YAREFN 顺序规则 |
| 建卖触发方式对照（`r5`） | 把建卖从「矿车低于战争工厂目标时补」改成「补到每精炼厂 4 辆」 | amz1 WIN 32,325 → WIN 33,878（25,441 帧排队 harv 14、27,331 帧卖掉 harv 15），其余 1v1 同基线；因此保留仅在矿车不足时触发的兜底 |

矿田诊断（`diag-eco`/`diag-fields`）：amz1 基地 16/28/44 格内分别有 95/120/257 个矿格（折合 23,700/28,475/66,950 资金）；Death1 各席 28 格内有 114–176 个矿格。25 格/厂上限在 amz1 为 5 座、在 Death1 为 5–7 座封顶，会压低 4v4 的精炼厂/矿车规模并改变前线兵力节奏，是 Death1/PowDrKeg 退步的主因。原始日志：`target/ai2x-lab/r6`（最终全矩阵与 flat120）、`rAO`、`rAP`、`rAQ`、`rW`、`rX`、`rAB`、`rAF`、`rAK`、`rAI`、`rZ`、`rT`、`rAL`、`rQ`、`rD`、`r5`、`diag-eco`、`diag-fields`。

## 第六阶段验收（2026-12-31 Plan/Trigger 分层与开局默认）

**结论：** 按确认的架构方案落地了纯逻辑的 Doctrine / Trigger / Plan / Rule / 建造通道仲裁（`strategic/plan.rs`），并把苏军兵营优先开局、单只侦察狗、矿田精炼厂上限切为默认。1v1 胜局明显加快（sov 27,233 → 23,395、amz1 32,325 → 27,668、cut65 28,289 → 27,032、amz13 25,028 → 25,669、amz7 21,348 → 23,438），all/yuri 保持平局，roulette 提前到 WIN 43,335；按用户决定接受 4v4 的退步作为下一轮战场决策的修复目标：death1 由 WIN 59,288 变为 DRAW 60,000（4/4 对 3/4，较消融 `rAQ` 的 4/4 对 2/4 改善），death7 由 DRAW 2/4 变为 LOSS 55,336，powdrkeg 由 DRAW 1/4 变为 LOSS 32,910。

- 代码：`feature/ai-2x-plan`，引擎仍为 `3400e9e562`，未改引擎、SDK 或零售数据。
- Wasm SHA-256：`f332f5530c0b8178162ee0139708adbdc2453c8d8dd9e5e628620b7955251ccc`（49,216 字节）。
- 纯单测：`rustc --edition=2024 --test src/strategic/plan.rs` 6 项通过；`rustc --edition=2024 --test src/policy.rs` 3 项通过。
- 对照基线为第五阶段 `6455e44d788b8509c37ed53fc258476267a5ee7b4b67f9cc1230d82ab21b2290`（`r6` 日志）；本阶段矩阵日志 `plan5`（`sov`/`amz13`/`roulette`/`death1` 取自同一 wasm 哈希的 `plan4` 运行）。

| 验收项 | 第五阶段（安全默认） → 本阶段（开局默认） |
|---|---|
| sov-brutal | WIN 27,233 → WIN 23,395 |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 32,325 / 21,348 / 25,028 → WIN 27,668 / 23,438 / 25,669 |
| cut65 | WIN 28,289 → WIN 27,032 |
| death1 (4v4) | WIN 59,288 (4/4 对 0/4) → DRAW 60,000 (4/4 对 3/4) |
| death7 (4v4) | DRAW 60,000 (2/4 对 4/4) → LOSS 55,336 |
| powdrkeg (4v4) | DRAW 60,000 (1/4 对 4/4) → LOSS 32,910 |
| roulette (4v4) | WIN 58,985 (4/4 对 0/4) → WIN 43,335 (4/4 对 0/4) |
| 算力与公平 | 11 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；ops 最高 415,781（roulette 单席，超过 400,000 验证目标 15,781，仍低于 500,000 引擎硬上限；其余格最高 341,488）；11 局 `resell=0` |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=d1d94e344859438c`（引擎未改） |

### 本阶段机制（架构落地）

- **`strategic/plan.rs`（纯逻辑，无 SDK、无状态）**：
  - `Doctrine` + `DOCTRINE` 收拢原 `production.rs`/`expedition.rs`/`runtime/mod.rs` 的开关并切换默认：`open_bar_first=true`（苏军）、`scout_dogs=1`、`dog_from=0`、`dog_until=6000`、`eco_ref_cap_on=true`、`ore_cells_per_ref=25`、`ore_radius=28`、`ref_cap_max=5`、`harv_per_ref=4`、`resell_on=true`、`yuri_cap=false`、`take_sov_inf=true`、`yuri_harv=true`、`sov_train_order=true`。
  - `build_order(side, d)` 数据表：苏军兵营优先 / 苏军经典 / 盟军 / 尤里四张 22 项建造计划，尤里保留 99 号 NAPSIS 槽；`OPENING_PLAN` 把电厂→兵营→侦察狗→精炼厂→战争工厂写成带触发器的步骤，单测断言其与苏军兵营优先表前缀一致。
  - `Trigger`（`MatchStart` / `FrameWindow` / `Side` / `SideNot` / `Phase` / `AtLeast` / `Below` / `Event`）、`Metric`、`OpeningPhase`、`PlanStep`（4 个触发器合取）、`PlanState`；`opening_dog_step(&DOCTRINE)` 供侦察狗生产判断，`opening_phase(view)` 推导开局阶段。
  - Rule 纯函数：`harv_cap`、`train_harvester_target`、`resell_harvester_target`、`resell_max_harvesters`、`ref_cap_for_cells`、`ore_cells_for_max_cap`、`ore_scan_due`、`resell_eligible`。
  - 建造通道仲裁 `BuildIntent` / `choose_build(power, plan_slot, resell_ready)`：电力闭环 > 建造计划步骤 > 建卖兜底 > 空闲。
- **接线**：`production.rs` 用 `plan::build_order` 与 `plan::choose_build` 重排 `kd_build`（行为与旧优先级链一致），建卖判定改走 `resell_eligible`，训练/矿车上限走 Rule；`expedition.rs` 侦察狗生产改走 `opening_dog_step` 触发器，仍保留指定一只侦察狗走公共航点、其余守家；`runtime/mod.rs` 读取 `DOCTRINE.take_sov_inf` / `scout_dogs`；`runtime/state.rs` 用编译期断言把 `plan::SLOT_*` 与现有槽位常量锁死；`runtime/doctrine_state.rs` 增加 `KD_PLAN_PHASE` 与 `KD_ECO_SCAN_*` 调查状态。
- **矿田调查分页**：`kd_ore_survey_step` 在每次访问推进一页（32 个矿格），达到 `ref_cap_max` 所需矿格数（默认 101）即停，避免单帧扫完 57×57 格；调查仍由首次精炼厂步骤触发（`kd_ref_cap` 启动），因此上限锁存从 3,256 帧推迟到约 3,301 帧，矩阵结果与一次性扫描一致（`sov` 23,395、`amz1` 27,668、`death1` 4/4 对 3/4、`roulette` WIN 43,335）。
- **文档**：`docs/ironmarshal/AI-2.0-ARCHITECTURE.md` 更新为分层架构、触发器/计划/规则/仲裁模型与下一轮迁移表。

### 已知残留与下一轮目标

- `roulette` 单席 ops 峰值 415,781 超出 400,000 验证目标（低于 500,000 硬上限，`stopped=no`）；后续用统一 `WorldView` 快照合并重复扫描、限制同帧重扫描来压回 400,000 以内。
- `death7` LOSS 55,336、`powdrkeg` LOSS 32,910 是默认开局后的退步；下一轮按架构表第 1–2 项做单位命令通道 owner + lease 与真正的战场决策（波次承诺/预备队、守家 vs 进攻取舍、目标选择、兵种组成响应），以这两格为主要修复目标。
- 单位命令通道租约、`Once`/`While`/`Edge` 触发器语义、按地图 profile 选择开局变体尚未落地，已在架构文档“下一轮改什么”列出。

## 第七阶段验收（2026-12-31 通道租约与战场规则）

**结论：** 在第六阶段 Plan/Trigger/Rule 分层上补齐了单位命令通道 owner + lease（`OrderOwner`/`OrderLease` + `operations/orders.rs` 48 槽租约表）、`Once`/`While`/`Edge` 触发器语义、尤里兵营优先开局，以及两条战场规则（守家全图召回、受威胁时保留半个地面波次）。标准矩阵：Death7 由 LOSS 55,336 变为 **DRAW 60,000（4/4 对 4/4）**，Death1 保持 DRAW 60,000（4/4 对 3/4），1v1 与 all/yuri 结果与第六阶段一致，roulette 仍 WIN 46,185（4/4 对 0/4），全部 11 局 ops 峰值压回 400,000 以内（最高 363,196）；PowDrKeg 仍 LOSS 32,898，作为下一轮战场决策目标。

- 代码：`feature/ai-2x-arbiter`，引擎仍为 `3400e9e562`，未改引擎、SDK 或零售数据。
- Wasm SHA-256：`7a281638594f5e2f563b9728c6fee65bc83bdd35d35deb854f8abc4ad33f086e`（50,252 字节）。
- 纯单测：`rustc --edition=2024 --test src/strategic/plan.rs` 9 项通过；`policy.rs` 3 项通过。
- 对照基线为第六阶段 `f332f5530c0b8178162ee0139708adbdc2453c8d8dd9e5e628620b7955251ccc`（`plan5`/`plan4` 日志）；本阶段矩阵日志 `arb4`。

| 验收项 | 第六阶段 → 本阶段 |
|---|---|
| sov-brutal | WIN 23,395 → WIN 23,395 |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 27,668 / 23,438 / 25,669 → WIN 27,668 / 23,438 / 25,669 |
| cut65 | WIN 27,032 → WIN 27,032 |
| death1 (4v4) | DRAW 60,000 (4/4 对 3/4) → DRAW 60,000 (4/4 对 3/4) |
| death7 (4v4) | LOSS 55,336 → **DRAW 60,000 (4/4 对 4/4)** |
| powdrkeg (4v4) | LOSS 32,910 → LOSS 32,898（残留） |
| roulette (4v4) | WIN 43,335 (4/4 对 0/4) → WIN 46,185 (4/4 对 0/4) |
| 算力与公平 | 11 局全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；ops 最高 363,196（Death7），全部低于 400,000；death7 `resell=1`，其余 10 局 `resell=0` |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0`，`flat120 final_hash=d1d94e344859438c`（引擎未改） |

### 本阶段机制

- **触发器语义**（`strategic/plan.rs`）：新增 `TriggerMode::{Once, While, Edge}` 与 `PlanState::{prev, done}` + `PlanState::step_active(index, step, view)`；`While` 持续激活、`Edge` 仅在假→真跳变激活、`Once` 每个 `PlanState` 最多一次，均有单测。
- **尤里兵营优先开局**：新增 `ORDER_YURI_BAR_FIRST`（含 99 号 NAPSIS 槽），`build_order` 在 `open_bar_first && yuri_bar_first` 时为尤里选择兵营优先；`Doctrine` 增加 `yuri_bar_first`、`lease_arbiter`、`defend_recall_all`、`wave_threat_keep` 开关。
- **单位命令通道租约**：`OrderOwner` 优先级 `Recovery(50) > Defense(40) = Strike(40) > Escort(20) > Scout(10) > None(0)`；`OrderLease { handle, owner, until }` 纯逻辑在 `plan.rs`，运行时表 `KD_LEASE_HANDLE/OWNER/UNTIL`（48 槽）与 `lease_can_claim/lease_claim/lease_release` 在 `operations/orders.rs`。`defense` 对 AA 集火与召回单位租用 300/360 帧，`strike` 对地面波次单位租用 600 帧，`squad` 派遣护矿租用任务时长并在释放时清理，`expedition` 侦察狗移动前检查 Scout 租约并租用 300 帧。
- **战场规则**：`defend_recall_radius2(threat, near_units)` 在威胁 ≥4 或（威胁 ≥2 且家边无防守单位）时全图召回，否则 30 格；`wave_send_count(ready, threat_near)` 常规留 1/4 在家、威胁 ≥2 时留 1/2、至少投入 1 辆；`strike` 使用后者，`defense` 使用前者。
- **消融记录**：严格 `Defense > Strike` 租约优先级使 Death1 掉到 1/4 存活（`arb1`）；严格 `Strike > Defense` 使 `all` 由平转败（`arb2`）；同级 + 不因租约过滤护矿候选保留 `all` DRAW 40,000、Death1 4/4 对 3/4、Death7 4/4 对 4/4（`arb4`）；`squad` 候选过滤租约单独消融让 `all` 变 LOSS 28,439（`ab-ns`）；关闭尤里兵营优先后 Death1 3/4、Death7 LOSS 53,531（`arb-yb`）；关闭守家全图召回与威胁波次保留后 Death1 LOSS 0/4、Death7 4/4 对 3/4（`arb-nr`）；整体关闭租约后 Death1 4/4 对 3/4、Death7 4/4 对 4/4（`arb-nl`）。原始日志：`target/ai2x-lab/arb4`、`arb1`–`arb3`、`arb-yb`、`arb-nr`、`arb-nl`、`ab-ns`。
## 第八阶段验收（2027-01-01 寻路稳定化回归修复）

**结论：** 试玩修复中为人类载具抖动加入的 code-2 重寻路队列稳定化原本作用于所有房舍，复测确认它把 4v4 的 AI/机器人寻路一并改坏：只把稳定化限定回活跃人类房舍（非 passive）后，Death1 由 LOSS 54,347（0/4 存活）恢复为 **DRAW 60,000（1/4 存活）**，与完全去掉稳定化的行为一致；人类载具的抖动修复保留。1v1 胜局/平局保持，canonical 指纹升为 `ironmarshal-sim-v5`。4v4 的 Death7/PowDrKeg 仍败、Roulette 仍平，且 Roulette ops 峰值 462,939 超过 400,000 验证目标，是下一轮战场决策与扫描压缩的输入。

- 代码：`feature/ai-2x-battlefield`，引擎改动仅 `src/sim/movement/track_fresh.rs`（稳定化只对活跃人类房舍生效）与 `src/sim/pathfinding/core.rs` / `core_tests.rs`（canonical v5）；Bot 源码未改，仍为 `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`。
- 纯单测：`python -m tools.cargo_run -- test -p vera20k-sim-pathfinding --lib core_tests` 25 项通过；`python -m tools.cargo_run -- check -p vera20k-sim` 通过。
- 标准矩阵日志：`target/ai2x-lab/ai2x_v5/`（同一 guarded sim-bench，零售数据 `WESTWOOD/RA2YR`，1v1 普通/冷酷与 4v4 参数同前）。

| 验收项 | 试玩 final4（v4，全房舍稳定化） → 本阶段（v5，仅人类稳定化） |
|---|---|
| sov-brutal | WIN 31,011 → WIN 34,062 |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 24,654 / 30,102 / 35,083 → WIN 24,654 / 30,102 / 34,895 |
| cut65 | WIN 30,949 → WIN 30,952 |
| death1 (4v4) | LOSS 54,347 (0/4) → **DRAW 60,000 (1/4 对 4/4)** |
| death7 (4v4) | LOSS 47,754 (0/4) → LOSS 45,848 (0/4) |
| powdrkeg (4v4) | LOSS 44,846 (0/4) → LOSS 45,182 (0/4) |
| roulette (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4) |
| 算力与公平 | 全部 `stopped=no`、`bot_audit=0`、`domains=0xf`；ops 最高 462,939（roulette 单席，超过 400,000 验证目标，仍低于 500,000 硬上限；其余最高 death7 405,351、powdrkeg 366,512、death1 319,743） |
| 无 Bot 寻路守卫 | `ironmarshal_sim=0000000000000000`，`flat120 final_hash=d1d94e344859438c`（回到合并引擎基线；v4 的 `69734d59426843eb` 含全房舍稳定化差异） |

### 机制与消融

- **稳定化限定人类房舍**（`track_fresh.rs`）：code-2 重寻路后若新首方向入口码为 2，只有活跃人类房舍（`owner_is_human && !multiplay_passive`）恢复旧路径队列；计算机/AI 保留原生重规划。引擎与 Bot 未改其他语义；canonical 前缀 v4 → v5，旧 v4 replay 不能用于 v5（见下）。
- **接口 batch hold 消融**：把 v4 的“所有活跃房舍豁免 interface hold”收回成仅人类房舍时，Death1 仍是 LOSS 54,347（结束帧/席位完全相同，仅 hash `ead08d884737489e` 因代码差异不同），说明接口 hold 豁免不是 4v4 退步主因，保持 v4 现状。
- **稳定化范围消融**：完全删除稳定化（全部房舍原生重规划）Death1 为 DRAW 60,000（1/4 对 4/4，hash `64b673f08c396369`），与 v5 的 Death1 逐项/hash 一致；v4 全房舍稳定化是 LOSS 54,347 的直接原因。仅人类稳定化保留人类 FV 抖动修复，同时让机器人/AI 回到原生寻路。
- **旧版机器人对照**：第七阶段 Bot（`7a281638…`）在同一 v5 引擎上 Death1 为 DRAW 60,000，4/4 存活且 Computer5 于 56,678 被击败、其余 AI 仅余 4–19 建筑；当前试玩 Bot 在 v5 上仅 1/4 存活且未能击毁 AI。说明试玩期的 AA/静态防空/侦察/苏军地面波次改动提高了对空生存，却牺牲了进攻产能；下一轮应做波次承诺/目标选择与防空-进攻产能平衡，而不是继续单点砍功能。
- **试玩 Bot 单点消融（v5 引擎，Death1）**：基线 DRAW 60,000（1/4）；关闭危机搬家 LOSS 46,407；关闭苏军地面波次 LOSS 52,934；只给苏军开局侦察 LOSS 59,841；关闭静态防空 LOSS 43,925；旧 AA 公式+关闭 AA 优先 LOSS 41,383；仅紧急空中威胁才优先 AA LOSS 43,218；关闭卡住释放/就绪过滤 LOSS 44,664；整套回退到第七阶段 AA 生产 LOSS 47,556。单项全部使存活变差，保留现状并记录为后续联合调参约束。

### 残留与下一轮

- 4v4 的 Death7（LOSS 45,848）、PowDrKeg（LOSS 45,182）仍败，Roulette 仅平（4/4 对 4/4）；第七阶段旧 Bot 曾达到 Death1 4/4 存活、Death7 4/4 平、Roulette WIN，需要在不撤销试玩防空/侦察修复的前提下补回进攻端。
- Roulette ops 峰值 462,939 超 400,000 目标；当前最高成本来自守家可见扫描（45 帧一次，候选 160 的 `get_many`/分页）与建筑放置/找矿的 `Find::cells` 扫描，下一步按架构表第 5 项合并重复扫描并缓存放置/矿田查询。
- replay 兼容：v4 replay 在 v5 下不可用，`replay_all_brutal_v4.vrep` 与试玩期 `replay_tick74263_1798792207.vrep` 已归档到 `target/ai2x-lab/legacy/`（后者命名为 `.v4.vrep`）。试玩目录改为 v5 录制并逐帧校验的 `replay_all_brutal_v5.vrep`（sha256 `d4eda4ef7505d786a02dc0f5d76dca1f44b68f5ee089bb0c729404a18b477e2f`，40,000 tick、40,000 个 hash 校验通过，final_state_hash `4577246768278373264` / `3f85a5af38898390`），并用部署后的 `target/playtest/vera20k.exe --replay-verify` 复核通过（sha256 `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`，166,830,592 字节；Bot Wasm 仍为 `865025f9…`）。
## 第九阶段验收（2027-01-01 进攻端恢复：首波后小上限防空）

**结论：** 试玩期的对空生产把苏军战车工厂的移动防空（Flak Track）排在装甲核心之前，且 `aa_want` 在敌机群记忆下最高要求 12 辆；首波地面波次送出 4–6 辆后主力坦克只剩 4–6 辆，工厂持续补防空而凑不回 8 辆，第二波及后续波次停摆。Death7 因此 45,848 帧全灭（0/4 存活，只毁掉 AI 4 座建筑）。把苏军开局后的小上限防空限定为“首波已发出、装甲至少 4 辆、基地地面威胁 < 8、敌机群存在时最多补 2 辆 Flak Track，其余仍先补装甲到 8 辆再补满防空目标”，既保留试玩防空/侦察/静态防空修复，又恢复波次重建：**Death7 由 LOSS 45,848（0/4）变为 DRAW 60,000（4/4 存活，摧毁 AI 25 座建筑）**；Death1 保持 DRAW 60,000（1/4 存活）；Roulette 保持 DRAW 60,000（4/4）；PowDrKeg 仍 LOSS 但存活由 45,182 延长到 48,070 帧；1v1 胜局/平局全部保持。Roulette ops 峰值 462,939 仍超 400,000 验证目标，是下一轮扫描压缩与守家/无基地恢复的输入。

- 代码：`feature/ai-2x-offense`，Bot 源码仅改 `bots/ironmarshal-bot/src/economy/production.rs::kd_train` 苏军分支（10 行新增）；盟军/尤里生产、静态防空、防空步兵、地面波次与守家规则未改；引擎未改（仍为 canonical `ironmarshal-sim-v5`）。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `164af892bbb757c2cd09affe7f4e3902414d8230e31f8e669159a3b669e878ee`（69,703 字节）。纯逻辑单测：`rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs` 9 项通过；`policy.rs` 3 项通过。
- 标准矩阵日志：`target/ai2x-lab/ai2x_offense_final/`（零售数据 `WESTWOOD/RA2YR`，11 格 + flat120；与上一阶段相同的 1v1/4v4 参数）。

| 验收项 | 第八阶段（v5，旧 Bot） → 本阶段（首波后 AA 上限） |
|---|---|
| sov-brutal | WIN 34,062 → WIN 35,079（仍胜，+1,017 帧） |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 24,654 / 30,102 / 34,895 → WIN 24,654 / 30,102 / 35,638（amz13 仍胜，+743 帧） |
| cut65 | WIN 30,952 → WIN 30,860（仍胜，-92 帧） |
| death1 (4v4) | DRAW 60,000 (1/4 对 4/4) → DRAW 60,000 (1/4 对 4/4)；存活席 Computer2 剩 9 建筑，AI 建筑损失 2/35/4/1（旧 Bot 1 席剩 7 建筑，AI 损失 2/1/2/1） |
| death7 (4v4) | LOSS 45,848 (0/4) → **DRAW 60,000 (4/4 对 4/4)**；四席存活分别剩 10/6/11/22 建筑，AI 建筑损失 5/0/9/11（共 25 座，旧 Bot 共 4 座） |
| powdrkeg (4v4) | LOSS 45,182 (0/4) → LOSS 48,070 (0/4)（仍败，存活延长 2,888 帧，AI 建筑损失 0） |
| roulette (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4)（结果与旧 Bot 逐项相同） |
| 算力与公平 | 全部 `stopped=no`、`bot_audit=0`、`domains=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值 roulette 462,939（仍超 400,000 验证目标，低于 500,000 硬上限；其余 death7 377,943、death1 371,450、powdrkeg 316,704） |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |

### 机制与消融

- **苏军首波后小上限防空**（`kd_train`）：`early_aa = aa_goal.min(2)`；仅当 `air_group && WAVES > 0 && main_t >= 4 && THREAT_NEAR < 8 && cur_aa < early_aa` 时，在 `main_t < 8` 之前插一辆 `ANTI_AIR`；之后仍先补装甲到 8 辆，再补满 `aa_goal`，最后 Kirov/装甲。首波之前（`WAVES == 0`）保持纯装甲优先，不拖慢 1v1 首波；`THREAT_NEAR < 8` 避免基地已被地面部队压住时抽走工厂产能。盟军/尤里和所有静态防空、防空步兵、守家/波次规则保持原样。
- **消融记录（均使用同一 v5 引擎，Death1/Death7 至少两格对照）**：
  - 全阵营把 AA 移到装甲/棱镜之后（V1）：Death7 DRAW 3/4、Death1 LOSS 49,040；否决。
  - 全阵营装甲前早补 AA 上限 4（V2）：Death7 LOSS 37,382、Death1 LOSS 57,732；否决。
  - 全阵营 `air_urgent` 早补 AA（V3）：Death1 LOSS 45,975、Death7 LOSS 50,316；否决。
  - 仅苏军装甲优先、无早期 AA（V4）：Death7 DRAW 4/4、Death1 LOSS 49,665；否决。
  - 仅苏军 `air_urgent` 早补满 `aa_goal`（V5）：Death1 LOSS 42,139、Death7 DRAW 1/4；否决。
  - 仅苏军 `main_t >= 4` 后早补上限 4（V6）：Death1 DRAW 1/4、Death7 LOSS 46,550；否决。
  - 仅苏军 `main_t >= 4` 后早补上限 2（V7/V8/V9，`THREAT_NEAR < 8` 与 `air_group || air_urgent` 变体结果相同）：Death1 DRAW 1/4、Death7 DRAW 4/4、Roulette DRAW 4/4、PowDrKeg LOSS 41,507（PowDrKeg 比旧 Bot 45,182 更早败）；因此再加 `WAVES > 0` 得到 V10，PowDrKeg 回到 48,070 且其余格保持，采用 V10。
- **Roulette 无基地恢复诊断**（仅临时诊断，未提交）：两个苏军席在约 9–10k 帧失去建造场后停在 `kd_no_yard_recovery`，约每 900 帧出现 `refused cmd 9 reason 4`（`QueueProduction` 前置条件不足）。临时日志显示 `wf=1–2, radar=1, depot=0, mcv=0, bq=0, vq=1` 且资金持续增长：没有建造场就无法排服务车厂/建造建筑，MCV 又依赖服务车厂，形成死循环。下一轮应优先保护早期建造场（提前静态防空/守家或提前搬家）或保留备用 MCV，而不是继续加无基地恢复的队列重试。

### 残留与下一轮

- Death1 仅 1/4 存活平局，Death7 4/4 存活但仍未击毁任何冷酷 AI（平局），PowDrKeg 仍 LOSS 48,070（四席全灭，AI 未损失建筑）；Roulette 4/4 平局且两个苏军席仍早失建造场。
- Roulette ops 峰值 462,939 仍超 400,000 目标；下一步按架构表第 5 项合并守家可见扫描与放置/矿田 `Find::cells` 查询。
- 1v1 胜局略慢（sov +1,017、amz13 +743 帧）但均保持胜利；后续若调 AA 上限需同时盯住这三格与 Death7 4/4。
- replay/部署：部署 Bot Wasm 已更新为 `164af892…`（`target/playtest/Bots/IronMarshal.wasm`，69,703 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `a28d55cb346e1c2a54237e0987b6fd3540325721e4c55d0cf82282608537600d`，40,000 tick、40,000 个 hash 校验通过，final_state_hash `4577246768278373264` / `3f85a5af38898390`）已用部署后的 `vera20k.exe --replay-verify` 复核通过。旧 Bot Wasm（`865025f9…`）与旧回放已归档到 `target/ai2x-lab/legacy/`。

## 第十阶段验收（2027-01-01 提前防空预警：两架敌机即触发反应式防空）

**结论：** 把反应式防空的两条预警阈值从“三架敌机才补防空步兵、四架才排静态防空”提前到“记住两架敌机就启动”，让 Death1/Roulette 的早期双基洛夫在摧毁建造场前遇到防空反应：**Death1 由 DRAW 60,000（1/4 存活）变为 DRAW 60,000（4/4 存活）**，**Roulette 由 DRAW 60,000（4/4 对 4/4）变为 DRAW 60,000（4/4 对 1/4）**，击败 Computer5@30972、Computer6@42288、Computer7@58610，仅剩 Computer8 4 座建筑；矩阵 ops 峰值由 462,939 降到 412,533，Roulette 单席峰值 389,440 回到 400,000 目标以内。代价是 Death7 由 4/4 存活退为 3/4（仍 DRAW，Computer1@45685 被击败，AI 建筑损失 6 对 25），PowDrKeg 仍 LOSS 且由 48,070 提前到 41,495；1v1 胜局/平局全部保持但四格变慢。作为本阶段取舍保留，并把 Death7/PowDrKeg 退步与 PowDrKeg ops 峰值残留写入下一轮。

- 代码：`feature/ai-2x-yard`（基于 `origin/main` `c327803b56`），仅改 `bots/ironmarshal-bot/src/economy/production.rs` 两处阈值及注释：`kd_aa_infantry` 的 `eff_air < 3` → `< 2`，`kd_build` 静态防空的 `aa_air >= 4` → `>= 2`；第九阶段苏军首波后小上限移动防空、静态防空放置、防空步兵、侦察、守家/波次规则均未改；引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `6ae760a1d03aca259d48e42ae0d273b952eb728dc1c5d5e2f6b24094d7d451b6`（69,703 字节）。纯逻辑单测：`rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs` 9 项通过；`policy.rs` 3 项通过。
- 标准矩阵日志：`target/ai2x-lab/ai2x_offense_y1/`（零售数据 `WESTWOOD/RA2YR`，11 格 + flat120；与上一阶段相同的 1v1/4v4 参数）。

| 验收项 | 第九阶段（首波后 AA 上限） → 本阶段（两机预警） |
|---|---|
| sov-brutal | WIN 35,079 → WIN 36,533（仍胜，+1,454 帧） |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 24,654 / 30,102 / 35,638 → WIN 26,675 / 31,733 / 33,836（三格仍胜；amz1 +2,021、amz7 +1,631、amz13 -1,802 帧） |
| cut65 | WIN 30,860 → WIN 32,069（仍胜，+1,209 帧） |
| death1 (4v4) | DRAW 60,000 (1/4 对 4/4；仅 Computer2 剩 9 建筑，AI 建筑损失 2/35/4/1=42) → **DRAW 60,000 (4/4 对 4/4)**；四席存活剩 12/15/10/17 建筑，AI 建筑损失 4/0/2/6=12 |
| death7 (4v4) | DRAW 60,000 (4/4 对 4/4；四席剩 10/6/11/22 建筑，AI 损失 5/0/9/11=25) → DRAW 60,000 (3/4 对 4/4)；Computer1@45,685 被击败，存活三席剩 4/9/4 建筑，AI 损失 0/0/5/1=6 |
| powdrkeg (4v4) | LOSS 48,070 (0/4；AI 建筑损失 0) → LOSS 41,495 (0/4；AI 建筑损失 0；四席分别于 36,907/37,320/40,261/41,495 被击败) |
| roulette (4v4) | DRAW 60,000 (4/4 对 4/4；AI 建筑损失 4/4/3/1=12) → **DRAW 60,000 (4/4 对 1/4)**；击败 Computer5@30,972、Computer6@42,288、Computer7@58,610，Computer8 仅剩 4 座 ATESLA，AI 建筑损失 8/15/23/17=63 |
| 算力与公平 | 全部 `stopped=no`、`bot_audit=0`、`domains=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值由 462,939 降到 **412,533**（powdrkeg，仍超 400,000 验证目标 12,533，低于 500,000 硬上限；roulette 389,440 已回到目标内；death1 365,848、death7 335,163，均低于第九阶段） |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |

### 机制与消融

- **两机预警**：`kd_aa_infantry` 在 `eff_air >= 2` 时就按 `decision::aa_want` 排队防空步兵（此前要等 3 架）；`kd_build` 在 `aa_air >= 2` 时就允许排静态防空（此前要等 4 架）。两者使用同一份已记忆敌机数量，目的是让早期双基洛夫在接近/投弹前就遭遇步兵与静态防空，而不是等第三/第四架出现才排产；第九阶段的苏军首波后移动防空上限保持不动。
- **消融记录（均使用同一 v5 引擎，Death1/Death7/PowDrKeg/Roulette 四图对照）**：
  - Y1（采用）：步兵阈值 2 + 静态防空阈值 2（全阵营）→ Death1 DRAW 4/4、Death7 DRAW 3/4、PowDrKeg LOSS 41,495、Roulette DRAW 4/4 对 1/4。
  - Y2 仅静态防空阈值 2：Death1 LOSS 54,574、Death7 LOSS 51,976、PowDrKeg LOSS 56,747、Roulette DRAW 4/4 对 3/4；否决。
  - Y3 仅防空步兵阈值 2：Death1 LOSS 55,145、Death7 LOSS 47,029、PowDrKeg LOSS 44,235、Roulette DRAW 4/4 对 4/4；否决。
  - Y4 阈值 2 但仅 `WAVES > 0` 后生效：Death1 LOSS 58,889、Death7 LOSS 57,207、PowDrKeg LOSS 48,070、Roulette DRAW 4/4 对 3/4；否决。
  - Y6 `eff_air <= 2` 时步兵上限 2、静态防空上限 1：Death1 LOSS 38,306、Death7 LOSS 51,459、PowDrKeg LOSS 47,303、Roulette DRAW 4/4 对 3/4；否决。
  - Y7 仅敌机近场（`ENEMY_AIR_NEAR >= 2 || ENEMY_AIR_POWER_NEAR >= 24`）才用阈值 2：Death1 DRAW 4/4、Death7 LOSS 49,044、PowDrKeg LOSS 43,506、Roulette DRAW 4/4 对 4/4；否决。
  - Y8 仅苏军阈值 2：Death1 DRAW 1/4、Death7 DRAW 1/4、PowDrKeg LOSS 49,808、Roulette DRAW 4/4 对 2/4；否决。
  - Y9 近场条件 `ENEMY_AIR_NEAR >= 1 || ENEMY_AIR_POWER_NEAR >= 12` 才用阈值 2：Death1 DRAW 1/4、Death7 DRAW 4/4、PowDrKeg LOSS 43,506、Roulette DRAW 4/4 对 4/4；否决。
  - Y10 仅非苏军阈值 2：Death1 DRAW 4/4、Death7 LOSS 37,206、PowDrKeg LOSS 31,911、Roulette DRAW 4/4 对 3/4；否决。
  - Y11 步兵阈值 2 + 静态防空阈值 3：Death1 LOSS 46,743、Death7 DRAW 3/4、PowDrKeg LOSS 54,900、Roulette DRAW 4/4 对 4/4；否决。
  - 单边或近场门控都无法同时保住 Death1 4/4 与 Death7/PowDrKeg，Y1 对两张最困难图的改善最大且 ops 峰值最低，因此采用 Y1 并停止继续在阈值上追调。

### 残留与下一轮

- Death7 由 4/4 退为 3/4（Computer1@45,685 被击败）且只摧毁 AI 6 座建筑（第九阶段 25 座）；PowDrKeg 仍 LOSS 且存活由 48,070 提前到 41,495。两格都是提前防空占用早期经济/进攻产能的代价，下一轮优先做波次承诺/集火与早期防御取舍，而不是继续单点调阈值。
- Roulette 虽从 4/4 平局改善到 4/4 对 1/4（剩 4 建筑），但仍是平局；苏军席 Computer2 仍在约 30k 后反复出现 `refused cmd 9 reason 4`（`QueueProduction` 前置条件不足），无建造场时无法排服务车厂/建造场，无基地恢复死循环仍在。下一轮优先保护早期建造场或保留备用 MCV/提前搬家。
- ops 峰值 412,533（powdrkeg）仍超 400,000 目标 12,533（低于 500,000 硬上限）；Roulette 389,440 已回到目标内。下一步按架构表第 5 项合并守家可见扫描与放置/矿田 `Find::cells` 查询，压回 400,000 以内。
- 1v1 全部保持胜利/平局，但 sov +1,454、amz1 +2,021、amz7 +1,631、cut65 +1,209 帧变慢（amz13 -1,802 帧变快）；后续调整需同时盯住这四格与 Death7 3/4。
- replay/部署：部署 Bot Wasm 已更新为 `6ae760a1…`（`target/playtest/Bots/IronMarshal.wasm`，69,703 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `a51bb529c3ca9cb539edb74695d20ec8aa923cb838bf85509042a3ba77cdcf63`，3,607,641 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `17535331470507611422` / `f35a0310f655951e`）已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第九阶段 Bot Wasm（`164af892…`）与旧回放（`a28d55cb…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_164af892.wasm`、`replay_all_brutal_v5_stage9.vrep`）。

## 第十一阶段验收（2027-01-02 经济后勤：尤里矿场计数与空闲矿车恢复）

**结论：** 修复尤里矿场计数（展开后的 YAREFN 与移动 SMIN 统一计入总矿场目标 20，移动 SMIN 上限 3，防止战车工厂无限补 SMIN 挤占军队产能），并加入空闲矿车/移动 SMIN 恢复（同格空闲 900 帧≈60 秒后按开局调查缓存的矿格重新采集或返回矿场，状态数组与 legacy 桥面恢复分离）。标准矩阵 11 格与 flat120 的结果、胜负、存活席、建筑/单位损失、日志均逐项复现第十阶段基线 `ai2x_offense_y1`（1v1 胜局/平局、Death1 4/4、Death7 3/4、PowDrKeg LOSS 41,495、Roulette 4/4 对 1/4），ops 峰值 413,649（PowDrKeg，较基线 412,533 增加 1,116，仍超 400,000 目标 13,649）；矿量门控与扩展基地代码保留但默认关闭（`ECO_ORE_GATE_ON=false`、`ECO_EXPANSION_ON=false`），避免在验证中伤经济或引入未稳定部署。

- 代码：`feature/ai2x-econ`（基于 `origin/main` `f30be0cefb`），仅改 Bot：新增 `economy/harvest.rs`（空闲矿车/移动 SMIN 恢复与矿量调查），修改 `economy/mod.rs`、`economy/production.rs`（Yuri 总矿场/移动 SMIN 上限、矿格缓存、默认关闭的扩展 MCV/服务车厂保险与矿量门控）、`economy/legacy.rs`（默认关闭的扩展选点/MCV 出工厂/卡住换点）、`runtime/state.rs`（`ECO_*` 开关与 `HARV_IDLE_*`、`ORE_CELL_CACHE` 状态）、`runtime/mod.rs`（保留原 150 帧 legacy 桥面恢复调用，新增 tick 末尾每 600 帧后勤调用）、`strategic/plan.rs`（`ECO_ORE_CELLS_PER_HARVESTER`、`YURI_MINE_TARGET=20`、`YURI_MOBILE_SMIN_TARGET=3`、`EXPAND_MIN_REFINERIES=2` 与纯规则/单测）。引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `c85515f90219fea8ffe4478f198b3c605a20df87cbccd4f7b347ed9e31f886f3`（75,326 字节）。纯逻辑单测：`rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs` 10 项通过；`policy.rs` 3 项通过。
- 标准矩阵日志：`target/ai2x-lab/stage11_final5/`（零售数据 `WESTWOOD/RA2YR`，11 格 + flat120；与上一阶段相同的 1v1/4v4 参数）。

| 验收项 | 第十阶段基线 `ai2x_offense_y1` → 本阶段 `stage11_final5` |
|---|---|
| sov-brutal | WIN 36,533 → WIN 36,533（逐项相同；`harvester off bridge` 日志恢复到 tick 23476） |
| all-brutal | DRAW 40,000 → DRAW 40,000 |
| yuri-brutal | DRAW 40,000 → DRAW 40,000 |
| amz1 / amz7 / amz13 | WIN 26,675 / 31,733 / 33,836 → 逐项相同 |
| cut65 | WIN 32,069 → WIN 32,069 |
| death1 (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4)，建筑/损失/开支逐项相同 |
| death7 (4v4) | DRAW 60,000 (3/4 对 4/4) → DRAW 60,000 (3/4 对 4/4)，逐项相同 |
| powdrkeg (4v4) | LOSS 41,495 (0/4) → LOSS 41,495 (0/4)，逐项相同 |
| roulette (4v4) | DRAW 60,000 (4/4 对 1/4) → DRAW 60,000 (4/4 对 1/4)，逐项相同 |
| 算力与公平 | 全部 `stopped=no`、`bot_audit=0`、`domains=0xf`、`domains_seen=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值 412,533 → **413,649**（powdrkeg，仍超 400,000 目标 13,649，低于 500,000 硬上限；roulette 389,440 → 390,544、death1 365,848 → 365,849、death7 335,163 → 335,165；yuri-brutal 274,633 → 283,217，为尤里后勤扫描带来的最大增幅 +8,584） |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |

### 机制与消融

- **尤里矿场计数**：`plan::yuri_mine_target` 在尤里 `yuri_cap` 下返回总矿场目标 20；`kd_yuri_mines(house)` 统计已展开 YAREFN、移动 SMIN 与在建矿场，`kd_train_other` 仅当 `kd_yuri_mines < 20` 且移动 SMIN 数量 `< YURI_MOBILE_SMIN_TARGET(3)` 时继续排 SMIN，否则把战车工厂让给军队。这样展开后的矿场不会被误当成移动矿车，也不会因每次展开又触发新一轮 SMIN 排产。
- **空闲矿车/移动 SMIN 恢复**：`economy/harvest.rs` 每 600 帧在 tick 末尾（`budget_left() > 250_000`）运行。标准矿车：空载、任务为 Guard/AreaGuard/Stop/Sleep（或非 Harvest/Return/Move/AttackMove 且空载）、`Moving==0`、同格停留 ≥900 帧、距最近矿场/基地 >6 格、距上次恢复 ≥300 帧时，从开局调查写入的 `ORE_CELL_CACHE`（最多 16 格）按距离、拥挤、已分配、敌情与尤里已占矿场惩罚评分选矿，发 `Order::harvest`；无缓存目标时移向最近矿场/基地（>8 格才发移动）。尤里只处理移动 SMIN（不把展开 YAREFN 当矿车），空闲 900 帧发 `Order::harvest` 到缓存矿点，交给原版 SlaveManager 自动寻矿/展开。恢复路径不做 `Find::cells` 全图扫描；独立使用 `HARV_IDLE_*` 状态，legacy `kd_harvester_bridge` 仍在原 150 帧相位用 `HARV_HANDLE/CELL/SINCE` 处理桥面卡住（每 300 帧移回矿场）。
- **默认关闭的矿量门控与扩展基地**：`ECO_ORE_GATE_ON=false` 关闭矿量感知的精炼厂/矿车上限（`eco_harvester_target*`、`eco_ref_cap_now` 与 `kd_eco_survey` 运行时不调用）；`ECO_EXPANSION_ON=false` 关闭扩展 MCV 排产、服务车厂保险与 `expansion_move` 选点/部署/卡住换点代码（`expansion_move` 仍保留 MCV 出工厂检查、可放置 YARD 选点、1800 帧卡住换矿点与成功清理状态）。
- **消融记录（均使用同一 v5 引擎）**：
  - `yuri20mc`（总矿场 20 + 移动 SMIN 上限 3，无后勤）在 death1/death7/roulette 与第十阶段基线逐项完全一致；总矿场上限 16 会在 roulette 约束尤里（AI 4/4 存活、ops 407k+）；无移动 SMIN 上限时目标 8/10/12/16 会使尤里持续造 SMIN 不造军队（death1/death7 0/4）；因此取 20/3。
  - `ECO_ORE_GATE_ON` 开启（gate2/gate4）：death1 2/4、death7 0/4；否决，默认关闭。
  - 矿车生产排在军队前（eco_v5/v6）：death1 0/4；否决。
  - `ECO_EXPANSION_ON=true`（20k/3000/16 条件）：death1 2/4、death7 3/4、powdrkeg 4/4、roulette 4/4；收紧到 30k/4000/20 后四图均不触发（等同关闭）；MCV 仍出现停在工厂 0,0/未部署，故默认关闭。
  - 陆地 `Moving==1` 卡住恢复：all-brutal 32k 败、roulette 行为漂移；移除，只保留空闲恢复与 legacy 桥面恢复。
  - 恢复路径用 `Find::cells` 全图矿格扫描：单次 ops 峰值 472k+；改为只用开局调查缓存的 16 个矿格，零全图扫描。
  - 共享 `HARV_SINCE` 导致 sov-brutal 丢失 tick 23476 `harvester off bridge` 并偏离 36,533 帧；分离 `HARV_IDLE_*` 后恢复基线 36,533 帧与桥面日志。

### 残留与下一轮

- 标准矩阵中新增的空闲恢复日志触发 0 次（legacy 桥面恢复在 sov-brutal tick 23476 正常触发）；用户试玩中的矿车罢工/堵车场景是否命中空闲 900 帧条件需试玩确认，陆地移动中堵车与矿田枯竭后的扩展基地仍是下一轮重点。
- 经济枯竭：矿量门控与扩展基地默认关闭，尚未解决矿田耗尽后的第二基地/搬家与 MCV 卡在工厂 0,0 的问题；`ECO_EXPANSION_ON` 需先修复部署成功率并单独消融。
- 用户其余试玩反馈尚未实现：基洛夫二维编队与沿途轰炸、进攻目标重评与持续攻击、基地转移/选址/多基地、炸桥修桥（legacy `bridge_doctrine` 未接现役）、海军/飞碟/兵种战术与战术测试工具、寻路闪烁。
- ops 峰值 413,649（powdrkeg）仍超 400,000 目标 13,649；yuri-brutal 因尤里后勤扫描增加 8,584，仍低于 400,000。下一步按架构表合并重复扫描，压回目标内。
- 1v1 与 4v4 结果与第十阶段完全一致，无胜负退步。
- replay/部署：部署 Bot Wasm 已更新为 `c85515f9…`（`target/playtest/Bots/IronMarshal.wasm`，75,326 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `e346b97e889306349ec105fbad7f441d5f5d486f7d0d688052fab9aa1b63cd11`，3,607,597 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `17535331470507611422` / `f35a0310f655951e`）已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第十阶段 Bot Wasm（`6ae760a1…`）与旧回放（`a51bb529…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_6ae760a1.wasm`、`replay_all_brutal_v5_stage10.vrep`）。

## 第十二阶段验收（2027-01-02 基洛夫二维编队与沿途轰炸）

**结论：** 为苏军基洛夫翼加入二维编队与沿途轰炸：翼规模 ≥4 时把整翼按 2D 槽位分配到可见敌建筑（每建筑最多 4 机、1 格偏移，全部落在 Kirov 1.5 格轰炸射程内），逐机 `attack_move` 沿途自动轰炸并在建筑减少后持续重分配到剩余建筑；翼 <4 保留原直攻集火。标准矩阵 1v1 全部加快（sov 36,533→35,007、amz1 26,675→25,624、amz7 31,733→25,905、amz13 33,836→32,023、cut65 32,069→31,474），**Roulette 由 DRAW 60,000（4/4 对 1/4）变为 WIN 51,985（4/4 对 0/4）**；all/yuri、Death1 4/4、Death7 3/4、PowDrKeg LOSS 41,495 保持不变；ops 峰值 412,479（PowDrKeg，仍超 400,000 目标 12,479，Roulette 由 390,544 降到 372,496）。

- 代码：`feature/ai2x-kirov`（基于 `origin/main` `cd8053cd91`），仅改 Bot：`strategic/plan.rs`（`KIROV_FORMATION_MAX`、`kirov_formation_offsets` 纯几何函数与单测）、`runtime/doctrine_state.rs`（`KD_KIROV_FORMATIONS/ORDERS/SENT_N` 与 64 槽 `KD_KIROV_ASSIGN_*`）、`tactical/strike.rs`（`kd_soviet_air` 编队/沿途轰炸/到达重分配与日志）。引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `892e00145d55d8f097a52a6ae351d4280ad9dda0ce92cc8036ee65a254b53577`（77,841 字节）。纯逻辑单测：`rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs` 11 项通过；`policy.rs` 3 项通过。
- 标准矩阵日志：`target/ai2x-lab/stage12_final/`（零售数据 `WESTWOOD/RA2YR`，11 格 + flat120；与上一阶段相同的 1v1/4v4 参数）。

| 验收项 | 第十一阶段基线 `stage11_final5` → 本阶段 `stage12_final` |
|---|---|
| sov-brutal | WIN 36,533 → **WIN 35,007**（-1,526 帧；编队日志 18 条） |
| all-brutal | DRAW 40,000 → DRAW 40,000（盟军无基洛夫编队） |
| yuri-brutal | DRAW 40,000 → DRAW 40,000（尤里无基洛夫编队） |
| amz1 / amz7 / amz13 | WIN 26,675 / 31,733 / 33,836 → **WIN 25,624 / 25,905 / 32,023**（-1,051 / -5,828 / -1,813 帧；编队日志 10 / 22 / 24 条） |
| cut65 | WIN 32,069 → **WIN 31,474**（-595 帧；编队日志 18 条） |
| death1 (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4)，逐项相同（无 ≥4 基洛夫翼） |
| death7 (4v4) | DRAW 60,000 (3/4 对 4/4) → DRAW 60,000 (3/4 对 4/4)，逐项相同 |
| powdrkeg (4v4) | LOSS 41,495 (0/4) → LOSS 41,495 (0/4)，逐项相同 |
| roulette (4v4) | DRAW 60,000 (4/4 对 1/4) → **WIN 51,985 (4/4 对 0/4)**；四席存活剩 14/33/35/36 建筑，Computer5–8 全部被击败（编队日志 46 条） |
| 算力与公平 | 全部 `stopped=no`、`bot_audit` 全零、`domains=0xf`、`domains_seen=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值 413,649 → **412,479**（powdrkeg，仍超 400,000 目标 12,479，低于 500,000 硬上限；roulette 390,544 → 372,496、death1 365,849 不变、death7 335,165 → 335,113；1v1 全部下降：sov 221,910→218,447、amz1 219,243→216,321、amz7 231,241→226,822、amz13 245,845→241,193、cut65 240,840→237,613、all 207,381→202,262、yuri 283,217→274,578） |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |

### 机制与消融

- **二维编队与沿途轰炸**：`kirov_formation_offsets` 生成 cols×rows 的 2D 网格偏移（整数确定性，含朝向旋转）；`kd_soviet_air` 在 `zn >= KD_KIROV_FORMATION_MIN(4)` 时收集 `ENEMY_BLD_N` 槽中仍在图上的可见敌建筑，按翼索引轮转分配到各建筑（`i % bld_n`），同建筑内按组索引取 1 格间距的 2D 偏移（2×2 时四角距中心 1.4 格，3×3 时全在 1.4 格内，匹配 Kirov `Range=1.5` 的 CellRangefinding 判定），逐机发 `Order::attack_move`，飞行途中自动轰炸路线附近目标，到达后在建筑被毁/列表减少时自动重分配到剩余建筑。无可见建筑时用 `push_cell` 目标与动态间距（可见建筑 ≥4 时 3 格、2–3 时 2 格、否则 1 格）的 2D 探雾网格。每次编队输出 `ironmarshal: kirov formation n <sent> wing <zn> bld <n> goal <x>,<y> probe <0/1> force <0/1>`。
- **到达重分配与不打断轰炸**：64 槽分配表 `KD_KIROV_ASSIGN_HANDLE/DEST/AT` 记录每机最近目标与发令帧；`kirov_available` 保留 `Mission::Attack` 中的轰炸，`Mission::Move/AttackMove` 仅在无分配、距目标 ≤2 格（已到达）或超过 9000 帧超时时才可重新分配；首次达到 4 机时 `KD_KIROV_SENT_N < 4` 触发一次整翼强制编队（把此前按旧逻辑直攻的 1–3 机也拉入 2D 槽位），此后只派可用/新机。翼规模 <4 时重置 `KD_KIROV_SENT_N` 并原样走旧直攻/探雾分支，避免单/双机路径轰炸被防空消耗。
- **消融记录（均使用同一 v5 引擎）**：
  - 基线第十一阶段（关闭编队）：sov WIN 36,533、amz1 26,675、amz7 31,733、amz13 33,836、cut65 32,069、roulette DRAW 4/4 对 1/4；其余格同本阶段。
  - 单目标网格版（cand3，先前的 2D 网格围绕主目标格、未按敌建筑分配）：强制基洛夫场景（amazon seed1 normal,hard，50,000 tick）50,000 DRAW，AI 剩 2 建筑，24 架基洛夫停在空槽位 `Mission::Move`；改为按敌建筑分配后同一场景 **WIN 23,359**（旧直攻基线 24,984）；否决单目标网格版。
  - 最小翼规模 1（单机即编队）：sov-brutal DRAW 40,000、roulette DRAW 60,000 4/4 对 4/4；否决。
  - 最小翼规模 2：sov-brutal WIN 36,116、roulette DRAW 60,000 4/4 对 3/4；否决。
  - 最小翼规模 4（采用）：sov-brutal WIN 35,007、roulette WIN 51,985 4/4 对 0/4。
  - 槽位间距 0（同建筑基洛夫全叠在建筑格）对 2D 间距 1：sov-brutal WIN 35,066 对 WIN 35,007；2D 间距 1 略快且可见编队，保留。
  - 强制基洛夫诊断（提前雷达/实验室建造顺序 + 强制基洛夫排产）：旧直攻 WIN 24,984 对完整编队 WIN 23,359；验证编队路径轰炸在无地面支援的纯基洛夫场景也更快结束。

### 残留与下一轮

- 基洛夫编队仅在翼规模 ≥4 时启用，1–3 机保留直攻集火；Death1/Death7/PowDrKeg/all/yuri 无 ≥4 基洛夫翼，结果与第十一阶段逐项相同。
- 地面波次的进攻目标重评与持续攻击尚未实现（基洛夫已具备到达后重分配）；其余试玩反馈仍待下一轮：基地转移/选址/多基地（`ECO_EXPANSION_ON=false` 代码保留）、炸桥修桥（legacy `bridge_doctrine` 未接现役）、海军/飞碟/兵种战术与战术测试工具、寻路闪烁。
- ops 峰值 412,479（powdrkeg）仍超 400,000 目标 12,479；Roulette 已降到 372,496，1v1 全部下降。下一步合并重复扫描压回目标内。
- 1v1 全部加快、Roulette 由平转胜，无胜负退步；Death1/Death7/PowDrKeg 保持不变。
- replay/部署：部署 Bot Wasm 已更新为 `892e0014…`（`target/playtest/Bots/IronMarshal.wasm`，77,841 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `4c8ee68ed989a65940aa16703af1bcac3c23832b7f1be4db977ad18a6a5d7c3b`，3,607,612 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `17535331470507611422` / `f35a0310f655951e`）已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第十一阶段 Bot Wasm（`c85515f9…`）与旧回放（`e346b97e…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_c85515f9.wasm`、`replay_all_brutal_v5_stage11.vrep`）。

## 第十三阶段验收（2027-01-02 地面进攻目标重评与持续攻击）

**结论：** 为地面波次加入目标重评与持续攻击：正常波次记录已投入单位与目标建筑句柄；当目标建筑被摧毁后，已投入且空闲的幸存单位（≥4 辆、距基地 >25 格、距上次持续攻击 ≥600 帧）重新调用 `kd_pick_enemy_building` 选择下一个可见敌建筑并继续 `attack`，探雾仍走原波次节奏，不足 4 辆时等待以保持波次集中。标准矩阵无退步且五格继续加快（sov 35,007→34,947、amz1 25,624→25,590、amz13 32,023→31,809、cut65 31,474→31,192；amz7 25,905 不变），Roulette 51,985→51,428，all/yuri、Death1 4/4、Death7 3/4、PowDrKeg LOSS 41,495 逐项不变；ops 峰值 412,479→412,477（PowDrKeg，仍超 400,000 目标 12,477）。

- 代码：`feature/ai2x-attack`（基于 `origin/main` `f3e3444da7`），仅改 Bot：`runtime/doctrine_state.rs`（`KD_WAVE_UNIT[96]`、`KD_WAVE_CONTINUE`、`KD_WAVE_CONTINUE_AT`、`KD_WAVE_TARGET_HANDLE`）、`tactical/strike.rs`（`wave_units_record`、`wave_unit_committed`、`kd_ground_continue`、`kd_ground_wave` 发波日志/目标句柄记录/持续攻击调用）。引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `3719cc1194a153272ce4a23a946c07ccc9cd410914f576d5b60b10266ce67807`（79,930 字节）。纯逻辑单测：`rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs` 11 项通过；`policy.rs` 3 项通过。
- 标准矩阵日志：`target/ai2x-lab/stage13_final/`（零售数据 `WESTWOOD/RA2YR`，11 格 + flat120；与上一阶段相同的 1v1/4v4 参数）。

| 验收项 | 第十二阶段基线 `stage12_final` → 本阶段 `stage13_final` |
|---|---|
| sov-brutal | WIN 35,007 → **WIN 34,947**（-60 帧；发波 7、持续攻击 7） |
| all-brutal | DRAW 40,000 → DRAW 40,000（发波 2、持续攻击 0） |
| yuri-brutal | DRAW 40,000 → DRAW 40,000（发波 6、持续攻击 0） |
| amz1 / amz7 / amz13 | WIN 25,624 / 25,905 / 32,023 → **WIN 25,590 / 25,905 / 31,809**（-34 / 0 / -214 帧；持续攻击 1 / 1 / 1） |
| cut65 | WIN 31,474 → **WIN 31,192**（-282 帧；持续攻击 1） |
| death1 (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4)，逐项相同（发波 6、持续攻击 0） |
| death7 (4v4) | DRAW 60,000 (3/4 对 4/4) → DRAW 60,000 (3/4 对 4/4)，逐项相同（发波 10、持续攻击 0） |
| powdrkeg (4v4) | LOSS 41,495 (0/4) → LOSS 41,495 (0/4)，逐项相同（发波 1、持续攻击 0） |
| roulette (4v4) | WIN 51,985 (4/4 对 0/4) → **WIN 51,428** (4/4 对 0/4，-557 帧；发波 31、持续攻击 4) |
| 算力与公平 | 全部 `stopped=no`、`bot_audit` 全零、`domains=0xf`、`domains_seen=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值 412,479 → **412,477**（powdrkeg，仍超 400,000 目标 12,477，低于 500,000 硬上限；roulette 372,496 → 372,494、death1 365,849 不变、death7 335,113 → 335,111；其余格 ±2 以内：sov 218,445、amz1 216,319、amz7 226,820、amz13 241,191、cut65 237,611、all 202,260、yuri 274,576） |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |

### 机制与消融

- **发波记录**：`kd_ground_wave` 正常发波成功时把实际送出的单位写入 `KD_WAVE_UNIT[96]`（每次发波先按当前存活地面坦克压缩旧表，再追加新单位），并记录 `KD_WAVE_TARGET_HANDLE`（可见建筑目标句柄；探雾波为 0）；同时输出 `ironmarshal: ground wave <N> sent <K> target x,y` / `probe x,y` 诊断日志。
- **目标重评与持续攻击**：每个 300 帧进攻访问且本 tick 未发新波时，`kd_ground_continue` 检查 `THREAT_NEAR < 8`、距上次持续攻击 ≥600 帧、上一次发波为可见建筑目标（句柄非 0）且该目标已不在图/生命为 0；然后从已收集的地面坦克中筛选已投入、可取得 `Strike` 租约、距基地 >25 格、非 `Mission::Attack/AttackMove/Move` 的空闲幸存单位，达到 4 辆后重新调用 `kd_pick_enemy_building(yard_cell)` 选下一个可见敌建筑，一次 `Order::attack` 发送并续 600 帧租约，输出 `ironmarshal: wave continue n <K> target x,y total <T>`。无可见目标时返回，探雾仍由原波次节奏负责；不足 4 辆时等待，避免小队添油。
- **消融记录（均使用同一 v5 引擎）**：
  - 朴素持续攻击（cand1：任意空闲已投入单位每 300 帧重发，含探雾波、无最小群规模/冷却）：sov-brutal WIN 36,972（慢 1,965 帧）、Death1 由 4/4 退为 2/4 DRAW、Roulette 由 WIN 退为 DRAW 60,000（4/4 对 4/4）、ops 峰值 427,745；否决。
  - 目标死亡门控 + 最小 4 辆 + 600 帧冷却 + 仅可见目标，但允许探雾波后继续（cand2，目标句柄为 0 时也继续）：amz1 由 WIN 25,624 退为 DRAW 40,000（AI 剩 29 建筑），其余格改善；否决。
  - 要求上次发波目标句柄非 0 且目标已死亡（cand3，采用）：全矩阵无退步，五格小幅加快、Roulette 51,428。
  - 最小群规模 1：sov WIN 37,040、amz1 WIN 25,750、Roulette WIN 59,974（ops 428,142）；否决。
  - 最小群规模 2：sov WIN 37,040、amz1 WIN 25,751、Roulette WIN 51,716（持续攻击 12 次）；否决。
  - 最小群规模 4（采用）：sov WIN 34,947、amz1 WIN 25,590、Roulette WIN 51,428。

### 残留与下一轮

- 持续攻击仅在“上一可见建筑目标已摧毁 + ≥4 辆已投入空闲幸存单位（距基地 >25 格）+ 600 帧冷却”时触发；不足 4 辆或探雾阶段仍由原波次节奏处理。Death1/Death7/PowDrKeg/all/yuri 持续攻击 0 次，结果与上一阶段逐项相同。
- 基洛夫已具备到达后按剩余建筑重分配；地面持续攻击本轮补齐。剩余试玩反馈：基地转移/选址/多基地（`ECO_EXPANSION_ON=false` 代码保留，MCV 停在工厂 0,0/部署成功率待修）、炸桥修桥（legacy `bridge_doctrine` 未接现役）、海军/飞碟/兵种战术与战术测试工具、寻路闪烁。
- ops 峰值 412,477（powdrkeg）仍超 400,000 目标 12,477；Roulette 372,494、Death1 365,849、Death7 335,111。下一步合并重复扫描压回目标内。
- 1v1 全部保持胜利/加快，Roulette 保持 WIN 且更快，Death1 4/4 与 Death7 3/4 不变，无胜负退步。
- replay/部署：部署 Bot Wasm 已更新为 `3719cc11…`（`target/playtest/Bots/IronMarshal.wasm`，79,930 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `6ce1c99046da9c51e9e0c66cd98bc5d56c3f52ccbe0a2a85a24e19b37f4a6e73`，3,607,604 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `17535331470507611422` / `f35a0310f655951e`）已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第十二阶段 Bot Wasm（`892e0014…`）与旧回放（`4c8ee68e…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_892e0014.wasm`、`replay_all_brutal_v5_stage12.vrep`）。

## 第十四阶段验收（2027-01-02 敌情扫描类型元数据缓存与 ops 峰值压缩）

**结论：** 把可见敌情扫描中按对象重复读取的类型事实（`Category`、单位 `Cost`、建筑权重）改为跨扫描的 128 槽开放寻址缓存，`get_many` 每对象属性由 6 项降为 5 项（保留 `Layer` 按对象读取以保证飞行/地面判定完全一致）；缓存满时回退到直接读取，场景开始重置。标准矩阵 11 格 + flat120 的结束帧、胜负、各席建筑/单位/开支、`bot_audit`、`domains`、`ironmarshal_sim` 与 flat120 `final_hash` 均与第十三阶段逐项一致；ops 峰值回到 400,000 目标以内：最高为 Death1 365,849（未变），PowDrKeg 412,477→**347,590**（-64,887）、Roulette 372,494→**324,496**（-47,998）、Death7 335,111→**287,829**（-47,282），其余格不变。

- 代码：`feature/ai2x-ops`（基于 `origin/main` `5be0191316`），仅改 Bot：`world_model/intel.rs`（`SCAN_PROPS` 6→5、`SCAN_TYPE_KEY/CAT/COST/WEIGHT` 缓存、`reset_scan_type_cache`、缓存满回退）、`runtime/init.rs`（场景开始重置缓存）。引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `b5ca2e5bfeb3e825328e80d9f300120f61a68a01857e6b9cc99a17bd7926d8ed`（80,032 字节）。
- 标准矩阵日志：`target/ai2x-lab/stage14_final/`（零售数据 `WESTWOOD/RA2YR`，与上一阶段相同的 1v1/4v4 参数；对照 `target/ai2x-lab/stage13_final/`）。

| 验收项 | 第十三阶段基线 `stage13_final` → 本阶段 `stage14_final` |
|---|---|
| 1v1 七格 | sov-brutal WIN 34,947、all-brutal DRAW 40,000、yuri-brutal DRAW 40,000、amz1 25,590、amz7 25,905、amz13 31,809、cut65 31,192 全部逐项相同 |
| death1 / death7 / powdrkeg / roulette | DRAW 60,000 (4/4 对 4/4)、DRAW 60,000 (3/4 对 4/4)、LOSS 41,495 (0/4)、WIN 51,428 (4/4 对 0/4) 全部逐项相同；各席建筑/单位/开支逐项一致 |
| 算力与公平 | 全部 `stopped=no`、`bot_audit` 全零、`domains=0xf`、`domains_seen=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值最高 **365,849**（death1，未变，低于 400,000 目标 34,151）；powdrkeg 412,477→**347,590**、roulette 372,494→**324,496**、death7 335,111→**287,829**；sov 218,445、amz1 216,319、amz7 226,820、amz13 241,191、cut65 237,611、all 202,260、yuri 274,576 不变 |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |

### 机制与消融

- **类型元数据缓存**：`SCAN_TYPE_*` 四张 128 槽静态表以类型引用 ID 哈希（乘法散列 + 线性探测）；首次遇到某类型时通过 `TypeRef(unit_type)` 读取 `Category`、`Cost` 并计算 `building_weight`，之后扫描直接命中缓存，不再对每个对象读取 `Category`，也不在每轮扫描重建 `cost_types`/`w_types` 线性表。`Layer` 仍保留在每对象 `get_many` 中，避免把同一类型在不同层（地面/空中）误判；表满时直接按类型读取并跳过缓存写入。`runtime::start` 调用 `reset_scan_type_cache` 清空键表，避免跨场景陈旧键。
- **消融记录（均使用同一 v5 引擎）**：
  - 候选上限 160→128（`ops_cand1`）：powdrkeg ops 412,477→375,667，但 Roulette 由 WIN 51,428 退为 DRAW 60,000（4/4 对 4/4）；否决，保持 160。
  - 错误缓存（`ops_cand2`：用对象 `Techno(raw)` 读取 `Category`、并把 `Layer` 从每对象读取移除）：sov 34,947→38,046、powdrkeg 41,495→37,543、roulette 由 WIN 退为 DRAW；否决。
  - 正确缓存（`ops_cand3` / 最终 `stage14_final`：`TypeRef` 读取 `Category`/`Cost`，保留每对象 `Layer`，加缓存满回退）：全矩阵逐项一致，最高 ops 365,849。

### 残留与下一轮

- ops 目标已达成：全矩阵最高 365,849（death1），PowDrKeg 与 Roulette 分别降到 347,590 / 324,496，均低于 400,000 目标；Death1 峰值未变，后续如继续压缩可优先看其非扫描路径。
- 基地转移/选址/多基地的 WIP 保存在未合并分支 `feature/ai2x-base`（commit `0bf8dca441`）：已定位并修复 MCV 在工厂内 `OnMap=0`/0,0 被 `owned()` 误认、战车工厂出口持续被堵无清障、落点到达阈值过宽、护航单位堵部署足迹、建筑封堵工厂出口走廊等根因；但提前启用扩展（`ECO_EXPANSION_ON=true`，含苏军服务车厂前置）在标准矩阵下使苏军 1v1 由胜转平、Roulette 由胜转平、Death1 退化，故未合并，`ECO_EXPANSION_ON` 仍保持 `false`。下一轮需在“安全门控（矿田枯竭/经济富余/后期）+ 部署成功率与收益验证”后再启用。
- 其余试玩反馈仍待下一轮：炸桥修桥（legacy `bridge_doctrine` 未接现役）、海军/飞碟/兵种战术与战术测试场景工具、寻路闪烁；以及架构表的地图 profile、情报估计/触发器冷却、离线参数优化。
- replay/部署：部署 Bot Wasm 已更新为 `b5ca2e5b…`（`target/playtest/Bots/IronMarshal.wasm`，80,032 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `233edfb61eb36abda22b8ad10621bafb0cf5e1247b84bebfc63bfad763c11f0f`，3,607,615 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `17535331470507611422` / `f35a0310f655951e`）已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第十三阶段 Bot Wasm（`3719cc11…`）与旧回放（`6ce1c990…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_3719cc11.wasm`、`replay_all_brutal_v5_stage13.vrep`）。

## 第十五阶段验收（2027-01-02 基地转移/选址/多基地安全启用）

**结论：** 在合并第十四阶段的基础上，修复基地转移/扩展/落点链路根因，并在安全门控下启用 `ECO_EXPANSION_ON=true`：只有第 35,000 帧后、基地稳定（单建造场、无 MCV/搬迁、战车工厂、≥3 精炼厂、≥16 兵力、非守家、近敌威胁 <2）且战车工厂空闲窗口可支配 ≥3,000 资金时才排扩展 MCV（苏军先补服务车厂），标准对局资金不足时不触发，因此标准矩阵 11 格 + flat120 的结束帧、胜负、各席建筑/单位/开支、`bot_audit`、`domains`、`ironmarshal_sim` 与 flat120 `final_hash` 均与第十四阶段逐项一致；ops 峰值全部低于 400,000（最高 Death1 365,921，较上阶段 +72）。新增 2v2 Death.mmx 富余局（Yuri bot）验证：35,416 帧排 MCV、36,316 帧出发、37,216 帧驱散护航并部署、37,366 帧第二建造场落成，40,269 帧 WIN，ops 峰值 298,296，`bot_audit` 全零。

- 代码：`feature/ai2x-base`（基于 `origin/main` `a58d09643e`，合并 WIP `0bf8dca441` 并收敛门控），仅改 Bot：`adapter/units.rs` + `lib.rs`（`owned_on_map` OnMap 过滤）、`economy/production.rs`（`kd_vehicle_exit_watch` 战车出口持续堵塞清障、`kd_expand_strong`/`kd_expand_mcv_due` 安全扩展门控、苏军服务车厂前置、`kd_train`/`kd_train_other` 接入出口监视）、`economy/legacy.rs`（`expansion_move` 改用 `owned_on_map`、落点避开记忆中的 `INTEL_CELL`/`ENEMY_PEAK_CELL`、工厂足迹内等待出口轨道、抵达阈值 d2<=4、部署前驱散护航、失败重试环扩大、MCV 丢失清理）、`operations/recovery.rs`（`relocate_move` 多 MCV 时选最靠近 `PREV_YARD_CELL` 的 MCV）、`runtime/mod.rs`（仅扩展状态/排产后 20,000 帧内调用 `expansion_move`）、`runtime/state.rs`（`ECO_EXPANSION_ON=true` 与出口清障状态）。引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `fb12c3aa5bd2378434e9425fb85c110c20cfd4c5957b51ebdd5b3550b6303cd1`（92,601 字节）。
- 标准矩阵日志：`target/ai2x-lab/stage15_final/`（零售数据 `WESTWOOD/RA2YR`，11 格 + flat120；对照 `target/ai2x-lab/stage14_final/`）；扩展验证日志：`target/ai2x-lab/stage15_expand_test/death_yuri_2v2.log`。

| 验收项 | 第十四阶段基线 `stage14_final` → 本阶段 `stage15_final` |
|---|---|
| 1v1 七格 | sov-brutal WIN 34,947、all-brutal DRAW 40,000、yuri-brutal DRAW 40,000、amz1 25,590、amz7 25,905、amz13 31,809、cut65 31,192 全部逐项相同 |
| death1 / death7 / powdrkeg / roulette | DRAW 60,000 (4/4 对 4/4)、DRAW 60,000 (3/4 对 4/4)、LOSS 41,495 (0/4)、WIN 51,428 (4/4 对 0/4) 全部逐项相同；各席建筑/单位/开支逐项一致 |
| 算力与公平 | 全部 `stopped=no`、`bot_audit` 全零、`domains=0xf`、`domains_seen=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值最高 **365,921**（death1，低于 400,000 目标 34,079）；powdrkeg 347,658、roulette 324,576、death7 287,925、sov 218,524、all 202,299、yuri 274,601、amz1 216,340、amz7 226,841、amz13 241,270、cut65 237,632（较上阶段 +21~+96） |
| 无 Bot 基线 | `flat120 final_hash=d1d94e344859438c`，`ironmarshal_sim=0000000000000000`（引擎未改） |
| 扩展验证（2v2 Death.mmx，Yuri bot） | `death_yuri_2v2`：35,416 `expansion mcv queued` → 36,316 `moving to ore 108,111 yard 95,79 d2 1193` → 37,216 `escort scatter units 2` / `deploy try 1` → 37,366 `expansion yard deployed count 1`；40,269 WIN，`stopped=no`、`bot_audit` 全零、`domains=0xf`、`ironmarshal_sim=0`，ops 峰值 298,296 |

### 机制与消融

- **MCV 在途/落点根因修复**：`owned_on_map` 过滤 `OnMap=1`，不再把战车工厂 limbo 中 `Cell=0,0` 的 MCV 当成在地图上；`expansion_move` 在 MCV 仍位于己方战车工厂 5x3 足迹内时不发 Move，等待生产者 Unload 出口轨道完成（曾见苏军 MCV 卡在 47,62）；抵达阈值由 d2<=64 收紧为 d2<=4；部署前每 300 帧驱散部署点 8 格内己方护航到 12 格环，重试环每 3 次外扩 6 格（最多 24 格），并在 MCV 丢失时清理扩展状态；候选落点对记忆中的 `INTEL_CELL`/`ENEMY_PEAK_CELL` 400 d2 内按距离扣分，避免把第二基地选进敌方兵力区。
- **战车工厂出口清障**：`kd_vehicle_exit_watch` 在 `Factory_Vehicle_Ready` 持续 ≥600 帧时检查所有己方战车工厂出口格（Location +5,+1）；若最便宜的己方建筑（电厂/防御/雷达/实验室/兵营/矿场/防空/服务车厂）覆盖出口格则卖掉，否则把出口 4 格内的己方军队/矿车驱散到 8 格外，日志 `exit clear sold blocker` / `exit clear scattered units`。
- **搬迁多 MCV 选择**：`relocate_move` 收集全部己方 MCV 并选择离 `PREV_YARD_CELL` 最近的一辆开往危机目的地，避免与扩展 MCV 并存时误把扩展 MCV 调走；`runtime` 只在 `EXPAND_CELL !=0` 或排产后 20,000 帧内且 `budget_left() > 300,000` 时调用 `expansion_move`，减少空闲期 ops。
- **安全扩展门控**：`kd_expand_strong` 要求 `ECO_EXPANSION_ON`、35,000 帧后、无搬迁/扩展状态、搬迁到达 ≥3,000 帧、排产冷却 ≥2,700 帧、单建造场、无 MCV、有战车工厂、≥3 精炼厂、≥16 兵力、非守家、`THREAT_NEAR < 2`；`kd_expand_mcv_due` 还要求 MCV 前置已满足（盟军服务车厂 / 尤里实验室）且 `Money >= 3000`（工厂空闲窗口可支配资金）。苏军服务车厂仅在 `plan_slot < 0`、有实验室+雷达+战车工厂且强门控成立、资金 ≥1,500 时补排。
- **消融记录（均使用同一 v5 引擎）**：
  - WIP 提前扩展（candidate4：18,000 帧、refs>=3、money>=5000、army>=20、苏军 15,000 帧补车厂 + 宽泛出口走廊放置惩罚）：Roulette 由 WIN 51,428 退为 DRAW 60,000，Death1 由 4/4 退为 2/4 被击败，sov 由 WIN 34,947 退为 DRAW 40,000；否决，并移除宽泛走廊放置惩罚，改用活跃出口清障。
  - 严门控无存款（35,000 帧、refs>=4、money>=8000、army>=24）：sov/amz1/roulette/death1 结果与基线相同，但 4v4 空闲窗口诊断显示 35,000 帧后资金仅 0–517，扩展完全不触发；最终放宽为 refs>=3、army>=16、money>=3000（标准矩阵仍不触发，富余 2v2 可触发）。
  - 52,000 帧存款门控（暂停可选生产队列攒 3,000 资金）：Death1/Death7 仍为平局，但各席统计发生变化（如 Death1 Computer4 资金 8,461→8,049、建筑 17→18、units_lost 197→176）且未成功排出 MCV；否决，避免标准矩阵无收益漂移。
  - 团队早期服务车厂保险（活跃队内可见检测 + `DEPOT_TEAM_EARLY_ON`）：Roulette 由 WIN 51,428 退为 DRAW 60,000 且 ops 峰值 418,194 超 400,000；Death7 由 DRAW 退为 LOSS 41,996；否决，开关保持 `false`。
  - 最终强富余门控：标准矩阵逐项不变；2v2 Death.mmx（Yuri bot，`--teams 1,1,2,2`，normal×4，seed 1）成功扩展并部署第二建造场（见上表），`bot_audit` 全零。

### 残留与下一轮

- 扩展只在真实富余（工厂空闲窗口资金 ≥3,000 且基地稳定）时触发；标准 4v4 对局各席资金长期贴近 0，因此标准矩阵不触发扩展、结果逐项不变；2v2 富余局已验证尤里扩展链路（排产→出发→驱散→部署第二建造场）。苏军服务车厂前置在标准矩阵与已测富余 2v2 中未触发（苏军富余局多因基地被毁无建造场），后续可用专门长局/富矿场景补一次苏军扩展验证。
- ops 目标保持达成：全矩阵最高 365,921（death1，低于 400,000 目标 34,079）；PowDrKeg 347,658、Roulette 324,576、Death7 287,925。
- 其余试玩反馈仍待下一轮：炸桥修桥（legacy `bridge_doctrine` 未接现役）、海军/飞碟/兵种战术与战术测试场景工具、寻路闪烁；以及架构表的地图 profile、情报估计/触发器冷却、离线参数优化。
- replay/部署：部署 Bot Wasm 已更新为 `fb12c3aa5bd2378434e9425fb85c110c20cfd4c5957b51ebdd5b3550b6303cd1`（`target/playtest/Bots/IronMarshal.wasm`，92,601 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `a2eff88f…`，166,830,592 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `ebff526dde8992bc4a8b5420526b95760d3a719e3f28b4c80957fed63cb6fefd`，3,607,587 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `17535331470507611422` / `f35a0310f655951e`）已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第十四阶段 Bot Wasm（`b5ca2e5b…`）与旧回放（`233edfb6…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_b5ca2e5b.wasm`、`replay_all_brutal_v5_stage14.vrep`）。

## 第十六阶段验收（2027-01-02 炸桥修桥、海军/飞碟/支援战术与战术测试工具）

**结论：** 接入炸桥/修桥、海军建造与出击、尤里飞碟吸矿/断电、支援单位后撤、GGI 部署滞回五类现役战术，并新增可复用的 `tools/ironmarshal_tactics.py` 战术测试套件（6 个专用场景 + 单测）。在合并上游 `baaedbb12b` 后的引擎（canonical `ironmarshal-sim-v5`，`target/playtest/vera20k.exe` sha256 `78f24f1e9c26b870cbdfa57f8363b517e2bd8440eb0d8dbe8d8f43c5a9704ced`，169,049,600 字节）上，标准矩阵相对本轮基线 `stage16_base`：1v1 七格保持 5 胜 2 平（sov/amz1/amz7/amz13/cut65 全胜，all 平、yuri 由 LOSS 转 DRAW）；Death7 由 LOSS 53,928 转 DRAW 60,000（1/4 存活）；PowDrKeg 仍 LOSS 但存活延长到 44,033 帧；Death1、Roulette 保持 DRAW；全部标准格 `stopped=no`、`bot_audit` 全零、`domains=0xf`、ops 峰值 **394,987**（Death1，低于 400,000 目标 5,013）；战术套件 6/6 PASS。代价是 all-brutal 仍平但 Bot 建筑 12→0、1v1 五格中四格变慢，且本轮基线已因上游合并改变（见下）。

- 代码：`feature/ai2x-tactics`（基于 `origin/main` `d061674606`，即合并上游 `baaedbb12b` 后的 main），仅改 Bot 与工具；引擎未改（仍为 canonical `ironmarshal-sim-v5`），不改 SDK 版本或零售数据。
  - 新增：`tactical/bridge.rs`、`tactical/navy.rs`、`tactical/disk.rs`、`tactical/units.rs`；`tools/ironmarshal_tactics.py`、`tools/tests/test_ironmarshal_tactics.py`。
  - 修改：`runtime/state.rs`（`KD_BRIDGE_ON`/`KD_NAVY_ON`/`KD_DISK_ON`/`KD_SUPPORT_ON`/`KD_GGI_HYSTERESIS_ON` 开关与 `KIND_NAVAL=4`）、`runtime/doctrine_state.rs`（桥/海军/飞碟/支援状态）、`runtime/init.rs`（`VisibleBridgeNeedsRepair` 属性探测）、`runtime/mod.rs`（桥策略最先执行，支援/海军出击接入访问尾部）、`strategic/plan.rs`（`OrderOwner::Bridge` 优先级 45）、`strategic/decision.rs`（桥风险/冷却、海军/支援/飞碟/GGI 纯规则与 3 项单测）、`tactical/defense.rs`（GGI 滞回与守家近 rally 去重）、`tactical/strike.rs`（尤里飞碟分支、支援加入地面波次但不计入波次门槛、基洛夫同目标去重）、`economy/production.rs`（海军排产/接船、支援与飞碟上限、船坞排产）。
- Bot 构建：`cd bots/ironmarshal-bot && cargo build --locked --release` 通过；最终 Wasm sha256 `265fab9dbd2323ba865e90b2e83d98a90f26757bf4c5b2c01f70637fbf83b79d`（104,549 字节）。纯逻辑单测：`decision.rs` 3 项、`plan.rs` 11 项、`policy.rs` 3 项通过；战术工具单测 5 项通过。
- 标准矩阵日志：`target/ai2x-lab/stage16_cand10/`（对照 `target/ai2x-lab/stage16_base/`；均使用合并引擎 `sim-bench_merged.exe`、零售数据 `WESTWOOD/RA2YR`、11 格 + flat120，参数与上一阶段相同）。注意：`stage16_base` 使用合并上游后的引擎 + 第十五阶段 Bot `fb12c3aa…`，其 Death7、Roulette、PowDrKeg 与 flat120 哈希已不同于本文件第十五阶段（旧引擎）记录；以下全部以 `stage16_base` 为准。

| 验收项 | 合并引擎基线 `stage16_base` → 本阶段 `stage16_cand10`/最终 Wasm |
|---|---|
| sov-brutal | WIN 27,437 → **WIN 30,294**（+2,857 帧） |
| all-brutal | DRAW 40,000 → DRAW 40,000（Bot 建筑 12、物体 27 → 建筑 0、物体 20；AI 建筑 42→45；仍平但地面存在感变弱） |
| yuri-brutal | LOSS 34,102 → **DRAW 40,000**（Bot 存活 20 建筑/70 物体，AI 26 建筑/43 物体） |
| amz1 / amz7 / amz13 | WIN 23,647 / 21,902 / 27,397 → **WIN 26,356 / 23,219 / 31,670**（+2,709 / +1,317 / +4,273 帧） |
| cut65 | WIN 23,587 → **WIN 23,296**（-291 帧） |
| death1 (4v4) | DRAW 60,000 (4/4) → DRAW 60,000 (4/4)；各席建筑 12/18/29/29 → 18/0/8/15，AI 建筑 44/23/29/28 → 45/36/37/34 |
| death7 (4v4) | LOSS 53,928 (0/4) → **DRAW 60,000 (1/4 存活)**；Computer3 剩 6 建筑，AI 建筑 46/44/26/29 → 45/43/27/20 |
| powdrkeg (4v4) | LOSS 31,969 (0/4) → LOSS **44,033** (0/4，+12,064 帧；Bot 全灭，AI 建筑 29/43/41/28 → 32/43/45/29) |
| roulette (4v4) | DRAW 60,000 (4/4 对 4/4) → DRAW 60,000 (4/4 对 4/4)；Bot 建筑 16/39/28/37 → 33/29/6/38，AI 建筑 45/35/45/44 → 45/43/45/43 |
| 算力与公平 | 全部 `stopped=no`、`bot_audit` 全零、`domains=0xf`、`domains_seen=0xf`、`ironmarshal_sim=0000000000000000`；ops 峰值 **394,987**（death1，低于 400,000 目标 5,013）；roulette 374,008、powdrkeg 359,325、death7 324,380、yuri 299,084、sov 217,938、all 145,440、amz1 211,675、amz7 201,228、amz13 219,563、cut65 198,860（基线最高 death1 416,203，已压回目标内） |
| 无 Bot 基线 | `flat120 final_hash=a8370c05ed20e6de`，`ironmarshal_sim=0000000000000000`（合并上游后的引擎基线） |
| 战术套件（`target/ai2x-lab/tactics/`，`tactics_report.json`） | 6/6 PASS：见下表 |

| 战术 case | 结果 | 关键标记 | ops 峰值 |
|---|---|---|---|
| support | PASS WIN 26,077 | `support standoff count=3` | 225,603 |
| disk | PASS DRAW 40,000 | `disk drain sortie=2`、`disk return=2` | 299,084 |
| ggi | PASS DRAW 40,000 | `ggi deploy toggle=3` | 145,440 |
| navy | PASS WIN 35,278 | `shipyard queued water=1`、`naval sortie ships=2` | 417,177（BayOPigs.mmx 94 物体；case 上限 450,000，低于 500,000 硬上限） |
| bridge | PASS DRAW 3,000 | `engineer bridge repair dispatch=1`、`bridge hut repaired=1` | 77,819 |
| bridge_blow | PASS DRAW 3,000 | `blow bridge deck=1` | 95,414 |

### 机制与消融

- **炸桥修桥（`tactical/bridge.rs`）**：`kd_bridge_doctrine` 在每次访问最前面、工程师任务之前运行（600 帧节流，预算 ≤300k 跳过）。先扫描己方视野内 `OnBridge=1` 的敌方单位（基地 50 格 d²≤2500 内，最多 2 页），低桥回退扫描 `BridgeDeck==2` 的地面敌人；按 `blow_bridge_wanted`（守军战力 > 敌群、无己方单位在桥面、非刚发波窗口、距上次爆桥 ≥2,700 帧）由最多 16 个可取得 `OrderOwner::Bridge`（优先级 45）租约的单位对桥面格发 `ForceAttackCell`，成功后租 300 帧并记 `blow bridge deck enemy N count N`。修桥分支受爆桥 2,700 帧锁、`bridge_repair_urgent(army>=18 && enemy_deck<3)`、`bridge_repair_risky` 与 450/1,350 帧冷却门控；选空闲（Guard/AreaGuard/Stop）工程师去最近可见中立 CABHUT（60 格内），捕获目标记忆 2,700 帧，记 `engineer bridge repair dispatch count N hut 1 at x,y`。修复完成同时接受 Owner 变为己方或工程师被 CABHUT 消耗（进入后从地图消失/生命归零），记 `bridge hut repaired count N`。`VisibleBridgeNeedsRepair` 仅在宿主暴露时使用（`BRIDGE_PROP_SUPPORTED`：-1 未知/0 不支持/1 支持）；读取失败时回退到 `own_deck>0 || BRIDGE_BLOWS>0`，且 `own_deck>0 && HealthPercent>=100` 跳过；CABHUT 扫描节流 1,200 帧、敌桥面扫描 600 帧。
- **海军（`tactical/navy.rs`）**：`kd_navy_build` 在 `kd_build` 末尾检查 `KD_NAVY_ON`、船坞类型、雷达、无现有船坞、≥3 精炼厂、战车工厂、frame≥28,500、近敌威胁 <4、兵力 ≥12、建造队列为空（`Factory_Building_Queued==0 && Factory_Building_Type==0`）且 1,800 帧节流；每 1,800 帧对基地 28 格内可见 `Passable_Float` 水域翻 4 页（每页 32 格），要求水格 ≥24 且距基地 >20 格的水格 ≥8，才排船坞并记 `shipyard queued water N`（Hills 等窄水图从 481 条重复排队降到 5 条）。`kd_navy_train` 在 `kd_train`/`kd_train_other` 开头接 `Factory_Naval_Ready`（`KIND_NAVAL=4`），船坞+3 精炼+战车工厂+12 兵力+frame≥30,000 后保持舰队 ≤4、主力舰 ≤2（`naval_capital_wanted` 要求已有 ≥2 艘且不同类型主力舰 <2），队列在途时不重复排。`kd_naval_sortie` 每 2,700 帧收集 NAVAL/NAVAL2，≥3 艘时 <30% HP 的伤舰回船坞，健康舰按 Strike 租约（600 帧）对可见敌建筑/新鲜情报点（`INTEL`/`KD_LAST_ENEMY_BLD`/`ENEMY_PEAK_CELL`/`WAVE_TARGET_CELL`）发 `attack_move`，记 `naval sortie ships N count N from x,y to x,y`。
- **尤里飞碟（`tactical/disk.rs`）**：`kd_air_strikes_other` 中尤里且 `KD_DISK_ON` 走 `kd_disk_raid`；收集最多 16 架飞碟，≥3 架才出击，优先从 `ENEMY_BLD_SLOTS` 选择可 drain 的 POWER/REFINERY（权重×100,000 − 距离²×8），回退 `kd_pick_enemy_building`；单次 sortie 只下一次 `Order::attack`，避免持续重发重置吸矿/断电路径；记录起始总 HP 与目标句柄，2,700 帧、总 HP 损失 ≥35% 或目标死亡时 `move_to` 回基地并冷却 1,800 帧，记 `disk drain sortie wing N target x,y count N` / `disk return wing N hp_loss N`。生产上限 `disk_wing_cap(2)=8`（其他阵营仍 22），防止飞碟挤占地面产能。
- **支援单位（`tactical/units.rs` + `strategic/decision.rs`）**：`support_wanted` 在装甲核心成型后小上限排支援车：苏军雷达+装甲 ≥8 最多 2 辆 V3，盟军实验室+装甲 ≥6 最多 2 辆幻影，尤里实验室+装甲 ≥8 最多 1 辆磁电；`kd_support_standoff` 每 300 帧（预算 >250k）让 `NearbyEnemyCount>0`、未移动且非 Move/AttackMove 的支援车向基地退 6 格（同格 no-op 跳过），记 `support standoff count N`。地面波次会把 SUPPORT 加入出击数组，但波次门槛仍按加入前 `armor_n` 计算，避免支援车虚增坦克数。
- **GGI 滞回（`tactical/defense.rs`）**：`ggi_deploy_wanted` 在敌机 ≥2 或敌机 ≥1 且近敌地面威胁 ≥2 时部署；`ggi_undeploy_wanted` 在敌机与近敌地面威胁都清零且距最近敌机 ≥900 帧时撤收；两次切换至少间隔 900 帧，日志 `ggi deploy toggle n N deployed N air N`。部署/撤收仍只处理基地 20 格内步兵。
- **寻路/下令稳定性（Bot 侧）**：基洛夫编队若已分配到同一目标格且距目标 d²≤4，不再重发 `attack_move`；`kd_home_defense` 对已在 AttackMove 且 `Destination` 距新 rally d²≤16 的单位保持原命令；支援后撤跳过同格重发。引擎侧未改，保留第八阶段“仅活跃人类房舍 code-2 恢复旧路径队列”的 v5 稳定化；本轮修复针对 Bot 重复下令造成的目标/路径重置，未用用户实际回放验证视觉症状是否完全消失。
- **战术测试工具（`tools/ironmarshal_tactics.py`）**：stdlib CLI，支持 `--bench/--wasm/--ra2-dir/--out/--from-logs/--case/--jobs/--threads/--max-ops/--json/--dry-run/--list`；从 `tests/maps/multilevel-high-bridges.map` 在输出目录生成 `bridge_repair.map`/`bridge_blow.map`（保留原始桥面/高台结构，分别布置断桥+中立修桥小屋与敌方过桥纵队）；解析任意 Bot 席位的 `bot seat`/`bot_audit`/事件/胜负与 ops，默认 400,000 上限（navy case 因 94 物体显式设 450,000），日志缺失、`stopped=yes`、audit 非零、ops 超限、未达结果或缺少标记均判失败。单测覆盖解析/审计/ops/失败路径/`--from-logs`/`--dry-run` 5 项。
- **消融与修复记录（均使用同一合并引擎）**：
  - 支援后撤 cand2（增加距离上界并在近敌时跳过 `Mission::Attack`）：all-brutal 与 yuri-brutal 由 DRAW 退为 LOSS；否决并回退到 cand1 行为（不设距离上界、不跳过 Attack，仅跳过 Move/AttackMove/Moving 并加同格 no-op）。
  - 海军水扫 cand11（`WATER_NEAR>=8` 时跳过重扫 + 每轮 2 页）：BayOPigs `shipyard queued water` 64（cand10 128）、仍 WIN 35,278、ops 仍 417,177；sov-brutal 仍 WIN 30,294、ops 217,938，无收益；否决并恢复 4 页/cand10，最终 Wasm 与 cand10 一致。
  - 修桥根因修复：最初在 Compatibility 默认座位读取 `VisibleBridgeNeedsRepair` 返回 Err 被 `.unwrap_or(0)` 当作 0，导致修桥永不派工；改为探测属性支持状态 + `own_deck/BRIDGE_BLOWS` 回退；随后发现 CABHUT 通过消耗工程师完成修复而非改 Owner，补“工程师消失也计完成”，并把小屋选择从最近基地改为最近工程师，修复后 bridge case 触发 1 次派工/1 次修复。
  - 早期候选 cand4（桥门控/扫描节流前）4v4 为 Death1 DRAW 60,000 ops 259,707、Death7 LOSS 58,742、PowDrKeg LOSS 44,033、Roulette DRAW 60,000 ops 258,674；最终 cand10 在保持 4v4 全部 <400k 的同时把 Death7 提升到 DRAW 60,000（1/4 存活）。

### 残留与下一轮

- 标准矩阵 1v1 仍为 5 胜 2 平，但 sov/amz1/amz7/amz13 较本轮基线慢 1,317–4,273 帧，cut65 快 291 帧；all-brutal 仍平但 Bot 建筑从 12 降到 0（地面存在感变弱），yuri-brutal 由 LOSS 改善为 DRAW。
- 4v4：Death7 由 LOSS 改善为 DRAW 但仅 1/4 存活（旧目标至少 3/4 未达）；Roulette 仍 DRAW（4/4 对 4/4，未恢复到旧引擎的 WIN）；PowDrKeg 仍 LOSS（0/4，存活延长 12,064 帧）；Death1 保持 DRAW 4/4。后续若继续调参，优先看 Roulette 与 Death7 的进攻/防空产能平衡。
- 战术套件 navy case 在 94 物体水图 ops 417,177，超过 400,000 标准目标但在 450,000 case 上限与 500,000 硬上限内；标准矩阵全部低于 400,000。下一步可定位 navy 最大 ops 访问（当前 2 页水扫消融无收益，说明峰值不在水扫）。
- 炸桥/修桥只在专用生成地图（3,000 帧）验证了触发、捕获/消耗完成与日志，尚未在真实试玩长局或用户回放中确认视觉与战术收益；海军/飞碟/支援/GGI 的触发以专用场景验证，标准矩阵中并非每格都会触发。
- 寻路闪烁的 Bot 侧重发根因已修复，但引擎侧 code-2 人类稳定化仍是第八阶段现状，需用户试玩确认视觉闪烁是否消失；若仍有，下一步应抓取实际回放/日志定位引擎寻路与渲染层。
- replay/部署：部署 Bot Wasm 已更新为 `265fab9d…`（`target/playtest/Bots/IronMarshal.wasm`，104,549 字节），引擎 `target/playtest/vera20k.exe` 未变（sha256 `78f24f1e…`，169,049,600 字节）；新回放 `target/playtest/replays/replay_all_brutal_v5.vrep`（sha256 `496e6c31ee3005b12b1f84aeb728a55df8819ee3b104923d06d06b47beaa2469`，3,571,422 字节，40,000 tick、40,000 个 hash 校验通过，final_state_hash `13034179282374756502` / 末帧 hash `b4e2b4ffd0b40896`）由合并引擎 `sim-bench` 以 all-brutal 设置（`--watchers 1 --computers 2 --bot 1=stage16_final.wasm --map amazon.mmx --seed 1 --difficulty normal,hard --countries America,Russia --ticks 40000 --live-vrep --verify-recording`）录制并已用部署后的 `vera20k.exe --replay-verify` 复核通过（exit 0）。旧第十五阶段 Bot Wasm（`fb12c3aa…`）与旧回放（`ebff526d…`）已归档到 `target/ai2x-lab/legacy/`（`IronMarshal_fb12c3aa.wasm`、`replay_all_brutal_v5_stage15.vrep`）。
