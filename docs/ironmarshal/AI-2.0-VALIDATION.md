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
