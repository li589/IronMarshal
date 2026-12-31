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
