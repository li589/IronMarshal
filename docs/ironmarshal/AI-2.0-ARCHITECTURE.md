# IronMarshal AI 2.x — 运行时架构与迁移计划

状态：第六阶段（2026-12-31，`feature/ai-2x-plan`）已把固定决策链抽成纯逻辑的 **Doctrine / Trigger / Plan / Rule** 分层，并落地建造通道仲裁与开局阶段状态；兵营优先开局、单只侦察狗、矿田精炼厂上限已切为默认。此前的第一至第五阶段迁移记录见 [AI 2.x 验收记录](AI-2.0-VALIDATION.md)。不重写制胜策略，不改引擎、SDK 版本或零售数据。

## 设计选择

- **沿用旧方案的边界**：游戏内只跑确定性规则；离线可以做参数比较、自博弈和候选验证，两者不共享运行时状态。不把 Python、模型服务或在线训练接入对局。
- **不平行重写一个 Bot**：保留当前基洛夫路线、盟军 4 架战机上限和尤里 1,200 帧地面出击冷却。把活跃路径拆开，旧策略只作为互斥的源码回退，不成为第二个同时下令者。
- **固定剧本是请求源，不是绕过动态系统的硬编码分支**：开局建造顺序、侦察狗时间窗、矿田精炼厂上限、矿车不足建卖等固定决策放在 `strategic/plan.rs` 的声明式数据与纯规则里，由调度器按触发器求值并作为某个通道的请求参与仲裁；守家、恢复、出击等动态系统按优先级抢占，不再靠「谁先 `return`」或复制数组来躲冲突。
- **先有能验证的分层，再有更复杂的判断**：当前观察模型沿用可见敌情、威胁与旧的 24 槽扇区记忆。可见对象、历史位置、将来的推断是不同事实；只有当帧可见的敌方对象可作为活跃索敌的直接目标。所有计划与规则只消费 `WorldView` 快照，不直接读 SDK 或下令。
- **增量迁移、可回滚**：纯逻辑层不依赖 SDK，可单独 `rustc --test`；行为改动逐项消融，重构不要求同 hash，但要求标准矩阵结果可对照。

## 已落地目录

```text
bots/ironmarshal-bot/src/
├── lib.rs                 SDK 回调绑定；逐步收缩旧策略的兼容导入
├── policy.rs              活跃产线/波次的首批整数参数，独立规则测试
├── strategic/
│   ├── decision.rs        独立整数决策规则（纯函数，可单测）
│   ├── plan.rs            Doctrine / WorldView / Trigger / Plan / Rule / 建造仲裁（纯逻辑，无 SDK）
│   └── legacy.rs          旧战略实现（互斥源码回退）
├── adapter/               观测入口、己方单位查询、正常订单、拒绝反馈与日志
├── runtime/               唯一调度入口、初始化、需要随对局保存的状态
├── world_model/           可见敌情扫描、活跃目标查询、有界历史扇区记忆
├── economy/               活跃产线/建造、兼容经济与建筑放置
├── operations/            展开、危机恢复、开图与中立油井任务
└── tactical/              守家、空袭、地面波次与现有战术手册
```

`plan.rs` 是纯 `no_std` 模块，不引用 `crate::*`、不碰静态状态，可单独运行：

```bash
rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs
rustc --edition=2024 --test bots/ironmarshal-bot/src/policy.rs
```

## 分层模型

```text
WorldView（每 visit 只读快照）
      │
      ├── Trigger 求值 ──> PlanStep / PlanState ──┐
      ├── Rule 纯函数  ──────────────────────────┤
      │                                          ▼
      └──────────────> 通道仲裁（Build / Inf / Vehicle / UnitOrders / Place）
                                                 │
                                                 ▼
                 执行器：kd_build / kd_train / defense / strike / expedition
                                                 │
                                                 ▼
                              adapter::commands 顺序下令
```

### Doctrine（数据表）

`strategic/plan.rs::Doctrine` 收拢原先散落在 `production.rs`、`expedition.rs`、`runtime/mod.rs` 的开关：`open_bar_first`、`scout_dogs` / `dog_from` / `dog_until`、`oil_engineers`、`eco_ref_cap_on` / `ore_cells_per_ref` / `ore_radius` / `ref_cap_max`、`harv_per_ref`、`resell_on`、`yuri_cap`、`take_sov_inf`、`yuri_harv`、`sov_train_order`。默认值 `DOCTRINE` 即当前上线配置；测试与消融可以传入变体而不重编 Wasm。

建造计划（`build_order`）按 `(side, doctrine)` 从静态表选择：苏军兵营优先 / 苏军经典 / 盟军 / 尤里四张表；尤里 99 号槽保留 NAPSIS 精神信标。`OPENING_PLAN` 把开局前四步（电厂、兵营、精炼厂、战争工厂）和并行的侦察狗步骤写成带触发器的步骤表，单测断言它与苏军兵营优先建造表前缀一致。

### WorldView（快照）

每次访问构建一次只读快照，字段包括：阵营、帧、资金、电力/建筑/单位计数、精炼厂/矿车/战争工厂、有效矿车（含在造）、精炼厂上限、战争工厂矿车目标、矿车硬上限、侦察狗数、威胁、建造队列空闲帧数、矿田格数、建卖状态等。未用字段保持默认值。执行器只在需要时填自己关心的字段，不额外扫敌。

### Trigger（触发器）

当前实现的触发器词汇（`Trigger` + `Metric` + `Event` + `OpeningPhase`）：

| 类型 | 含义 | 现有用例 |
|---|---|---|
| `MatchStart` | 对局开始/计划首次激活（`PlanState.started`） | 开局计划电厂步骤 |
| `FrameWindow { from, to }` | 帧时间窗（含端点） | 苏军侦察狗 0–6000 帧 |
| `Side(i64)` / `SideNot(i64)` | 阵营判断 | 侦察狗仅苏军；建卖排除尤里 |
| `Phase(OpeningPhase)` | 开局阶段（由常驻建筑推导：Start → PowerDone → BarracksDone → RefineryDone → WarFactoryDone） | 兵营/精炼厂/战争工厂步骤 |
| `AtLeast(Metric, n)` / `Below(Metric, n)` | 阈值比较 | 兵营已好、狗数量未达目标 |
| `Event(Event)` | 语义事件（ThreatNear / QueueIdle / RefsAtCap） | 触发器词汇与测试，供后续计划使用 |

`PlanStep` 是 4 个触发器的合取（全部满足才激活）；`PlanState` 记录计划是否已开始与当前开局阶段。后续可继续扩展 `Once`/`While`/`RisingEdge` 语义、冷却与超时字段，现有执行器只需读 `PlanStep::fired()`。

### Plan（固定决策链）

- 开局 Plan 由 `MatchStart` 触发；内部步骤按建筑阶段或条件推进，不是帧脚本。兵营/精炼厂/战争工厂是建造计划的前缀步骤；侦察狗是并行步骤：`Side(苏军) && FrameWindow(0..6000) && AtLeast(Barracks,1) && Below(Dogs, scout_dogs)`，`kd_scout_dogs` 用 `opening_dog_step(&DOCTRINE).fired(&view, &state)` 决定是否排狗，指定一只狗走公共航点、其余守家。
- 建造计划由 `build_order` 表驱动：每 visit 找第一条「现有数量 < 目标」的步骤；矿田上限只跳过超限的精炼厂步骤，不改变其余步骤顺序。
- `opening_phase()` 由常驻建筑推导阶段；`kd_build` 在建造通道空闲时采样，把变化写入 `KD_PLAN_PHASE` 并输出 `ironmarshal: plan opening phase <name>` 日志（受电力/队列提前返回影响，属诊断辅助）。
- 计划退出后约束仍在：矿车上限、矿田上限、建卖等以 Rule 形式持续评估，不随开局结束失效。

### Rule（持续规则）

`plan.rs` 中的纯函数规则（全部有单测）：

| 规则 | 函数 | 默认参数 |
|---|---|---|
| 每精炼厂矿车硬上限 | `harv_cap(refs, d)` | 4 辆/厂；无精炼厂时旧上限 3 |
| 战争工厂矿车目标 | `train_harvester_target(refs)` | 3 辆/厂，最高 12（盟军建卖目标最高 10） |
| 建卖矿车上限 | `resell_max_harvesters(refs, d)` | 4 辆/厂，最高 16 |
| 矿田精炼厂上限 | `ref_cap_for_cells(cells, d)` | 每 25 个可见矿格 1 座，向上取整，1–5 |
| 矿田测量时机 | `ore_scan_due(frame, last)` / `ore_cells_for_max_cap(d)` | 2,400–15,000 帧，每 3,000 帧一次；每次访问推进一页（32 个矿格），达到上限所需矿格数（默认 101）即停 |
| 矿车不足建卖兜底 | `resell_eligible(view, d)` | 非尤里、精炼厂达上限、有效矿车 < 战争工厂目标、矿车 < 硬上限、资金 ≥2,000、建造队列空闲 ≥240 帧、无在建/在卖临时厂 |

### Arbiter（通道仲裁）

当前落地的是**建造通道**的优先级仲裁（`choose_build`）：

1. `BuildIntent::Power`：低电/电力余量不足且电厂 < 14 时，电厂闭环永远优先（含取消非电厂在建项）。
2. `BuildIntent::Plan(slot)`：`build_order` 中第一条未满足的步骤。
3. `BuildIntent::Resell`：精炼厂不足时的建卖兜底（规则命中时才请求）。
4. `BuildIntent::Idle`。

`kd_build` 不再内嵌 `if/return` 优先级链，而是收集候选后交给 `choose_build` 分支执行。步兵/车辆队列仍按现有 JIT 执行器运行；**单位命令通道（守家/出击/侦察/护矿/开图）的显式 owner + lease 抢占**是下一阶段工作（见下表），当前继续用 Mission 检查与现有冷却避免互相覆盖。

## 每次访问怎么执行

1. `lib.rs` 保持初始化、每 15 帧访问、拒绝事件三类 Wasm 回调。`runtime` 检查本席、难度和阵营；同一次访问只进一套策略。
2. `adapter::observation` 区分「建造场不存在」「有句柄但坐标不可用」「在图上」。`strategic` 将其分别映射成恢复、等待、常规运行。后两者不得误进丢基地恢复。
3. 常规访问继续按既定顺序处理步兵、工程师/侦察、车辆/飞机、建筑、守家、空陆出击。保留线程无关的顺序、按帧冷却、产线在途等待和原来的队列 Ready 收货。每次新增扫描前先核对既有观测是否够用。
4. `world_model` 不下令。活跃目标查询必须在本席视角显式组合 `Visible` 与敌我关系；只记住的坐标只能用于之后的移动，不当作仍然活着的实体。24 槽历史扇区表目前仍主要由兼容策略使用；活跃路线保留原来的最近敌方建筑坐标。
5. 所有 `House::order` 通过 `adapter::commands` 顺序提交。该边界复用 SDK/宿主的玩家指令校验，不重复扫描、不改变同帧排序，不把入队成功当作执行成功。拒绝反馈仍由 `adapter::feedback` 处理。
6. 开局默认：苏军电厂 → 兵营 → 单只侦察狗探雾 → 精炼厂 → 战争工厂；精炼厂数量受基地 28 格内可见矿格上限约束；每精炼厂最多 4 辆矿车，矿车不足且条件满足时用建卖精炼厂兜底；尤里保持 3 SMIN + YAREFN 规则。

## 下一轮改什么

| 顺序 | 新能力 | 推进条件 |
|---|---|---|
| 1 | 单位命令通道的 owner + lease（守家/出击/侦察/护矿/开图），先行为等价再逐项打开 | 解决同 tick 后跑系统覆盖先跑命令的隐患；每个通道每 visit 只执行最高优先级请求 |
| 2 | 真正的战场决策：波次承诺与预备队、守家 vs 进攻取舍、目标选择（可见建筑/记忆格/公共航点）、兵种组成对敌情响应、卡住释放与集火/撤退微操 | 先修 PowDrKeg 早期压力与 Death1 退步；每项单独消融，标准矩阵不劣于当前基线 |
| 3 | 按地图 profile（基地附近矿格、出生点距离、玩家数）选择开局/经济 Plan 变体，而不是全局开关 | 用 `WorldView` 的 `ore_cells`/出生点等已有信息参数化；不读隐藏信息 |
| 4 | 在已有可见情报上输出带年龄、样本数和可信度的兵力/经济估计；触发器增加 `Once`/`While`/`Edge`、冷却与超时 | 先只读诊断，不重复扫敌，不拿记忆伪装成实时事实 |
| 5 | 离线优化首批整数参数、固定留出集和对手池 | 复用引擎已有 `sim-bench` 批量对比与 `--ai-report-dir`，只晋级可回滚的固定参数产物 |

## 验收与兼容约定

- 重构不追求不同 Wasm 的 `final_hash` 相同：引擎将模块身份与状态纳入哈希。比较结束帧、胜负、各席建筑/单位损失和开支；同一份 Wasm 重复运行或换线程时才要求哈希相同。
- `bot_audit` 每席全零、`stopped=no`、`domains=0xf`；500,000 ops 是引擎硬上限，本分支沿用低于 400,000 的较严验证目标，不放宽到旧方案的 450,000。第六阶段 `roulette` 单席峰值 415,781（4v4 大矿田 + 侦察/守家扫描同帧），低于 500,000 硬上限且 `stopped=no`，作为已知残留记录并在下一轮优化。无 Bot 的 `flat120` 仍要求 `ironmarshal_sim=0`、`final_hash=d1d94e344859438c`（合并上游 `3400e9e562` 后的引擎基线）。
- 纯逻辑单测：`strategic/plan.rs` 6 项、`policy.rs` 3 项通过；构建 `cargo build --locked --release` 通过。
- Bot 保存区布局由 Wasm 决定，不拿新 Wasm 替换运行中的旧 Wasm；多人参与者应使用同一份二进制。新旧 Wasm 不是可直接互换的存档状态格式。
- 当前验收用例和结果见 [AI 2.x 验收记录](AI-2.0-VALIDATION.md)，旧设计、实验和规则表不再当作活动规范，归入 [Achieve](Achieve/)。
