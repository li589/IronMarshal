# IronMarshal AI 2.x — 运行时架构与迁移计划

状态：第十四阶段（2027-01-02，`feature/ai2x-ops`）压缩敌情扫描 ops 峰值：把可见敌情扫描中按对象重复读取的类型事实（`Category`、单位 `Cost`、建筑权重）缓存到 128 槽开放寻址表，`get_many` 每对象属性 6→5（`Layer` 仍按对象读取，缓存满回退，场景开始重置）。标准矩阵 11 格 + flat120 的结束帧、胜负、各席数据、审计与引擎指纹逐项与第十三阶段相同；ops 峰值回到 400,000 目标内，最高 Death1 365,849，PowDrKeg 412,477→347,590、Roulette 372,494→324,496、Death7 335,111→287,829。此前第一至第十三阶段迁移记录见 [AI 2.x 验收记录](AI-2.0-VALIDATION.md)。不重写制胜策略，不改 SDK 版本或零售数据。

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
│   ├── plan.rs            Doctrine / WorldView / Trigger / Plan / Rule / 通道仲裁（纯逻辑，无 SDK）
│   └── legacy.rs          旧战略实现（互斥源码回退）
├── adapter/               观测入口、己方单位查询、正常订单、拒绝反馈与日志
├── runtime/               唯一调度入口、初始化、需要随对局保存的状态
├── world_model/           可见敌情扫描、活跃目标查询、有界历史扇区记忆
├── economy/               活跃产线/建造、兼容经济与建筑放置
├── operations/            展开、危机恢复、开图与中立油井任务、orders.rs 单位租约表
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

`strategic/plan.rs::Doctrine` 收拢原先散落在 `production.rs`、`expedition.rs`、`runtime/mod.rs` 的开关：`open_bar_first`、`yuri_bar_first`、`scout_dogs` / `dog_from` / `dog_until`、`oil_engineers`、`eco_ref_cap_on` / `ore_cells_per_ref` / `ore_radius` / `ref_cap_max`、`harv_per_ref`、`resell_on`、`yuri_cap`、`take_sov_inf`、`yuri_harv`、`sov_train_order`、`lease_arbiter`、`defend_recall_all`、`wave_threat_keep`。默认值 `DOCTRINE` 即当前上线配置；测试与消融可以传入变体而不重编 Wasm。

建造计划（`build_order`）按 `(side, doctrine)` 从静态表选择：苏军兵营优先 / 苏军经典 / 盟军 / 尤里兵营优先 / 尤里经典五张表；尤里 99 号槽保留 NAPSIS 精神信标。默认下苏军与尤里都走兵营优先（`yuri_bar_first=true`；盟军保持精炼厂优先，因为盟军兵营优先让 all 由平局转败）。`OPENING_PLAN` 把开局前四步（电厂、兵营、精炼厂、战争工厂）和并行的侦察狗步骤写成带触发器的步骤表，单测断言它与苏军兵营优先建造表前缀一致。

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

`PlanStep` 是 4 个触发器的合取（全部满足才激活）；`PlanState` 记录计划是否已开始、当前开局阶段，以及 8 个步骤的 `prev`/`done` 记忆。`PlanStep::fired()` 给出当前条件是否成立；`PlanState::step_active(index, step, view)` 按 `TriggerMode` 消费：`While` 条件成立期间持续激活，`Edge` 只在假→真跳变时激活，`Once` 每个 `PlanState` 最多激活一次。三种模式均有单测；开局侦察狗与建造步骤使用 `While`，后续一次性/边沿计划可直接复用同一状态机。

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
| 尤里矿场总数 | `yuri_mine_target(yuri_harv, refs)` | 尤里启用 `yuri_cap` 时总矿场（展开 YAREFN + 移动 SMIN + 在建）目标 20；移动 SMIN 上限 3 |
| 矿量感知矿车/精炼厂上限（默认关闭） | `eco_harvester_target(_from)` / `eco_ref_cap_now` | 每 2 个可见矿格 1 辆矿车，不低于精炼厂数；由 `ECO_ORE_GATE_ON=false` 门控 |
| 基洛夫编队槽位 | `kirov_formation_offsets(n, spacing, dx, dy)` | 2D cols×rows 网格偏移，整数确定性；可见敌建筑按翼索引轮转分配，1 格偏移保持轰炸射程；探雾用探测点网格 spacing 1–3 |
| 地面持续攻击（默认开启） | `kd_ground_continue` | 目标建筑死亡后，≥4 辆已投入空闲幸存单位（距基地 >25 格、距上次 ≥600 帧）重选下一可见敌建筑继续攻击；探雾走原波次节奏 |
| 安全多基地扩展（默认开启） | `kd_expand_strong` / `kd_expand_mcv_due` | 35,000 帧后、单建造场、无 MCV/搬迁、有战车工厂、≥3 精炼厂、≥16 兵力、非守家且近敌威胁 <2、工厂空闲窗口可支配 ≥3,000 资金；苏军先补服务车厂；标准对局资金不足不触发 |
| 桥炸毁/修复（默认开启） | `blow_bridge_wanted` / `bridge_repair_urgent` / `bridge_repair_risky` / `bridge_repair_cooldown` | 敌方过桥纵队强于守军且无己方桥面单位、非刚发波窗口时 `ForceAttackCell` 炸桥（`OrderOwner::Bridge` 租约 45）；修桥受 2,700 帧爆桥锁、风险门控与 450/1,350 帧冷却；CABHUT 捕获/消耗后计数 |
| 海军建造与出击（默认开启） | `kd_navy_build` / `kd_navy_train` / `kd_naval_sortie` / `naval_capital_wanted` | 雷达+3 精炼+战车工厂+12 兵力+28,500 帧且 28 格内可见开放水域 ≥24 格（远水 ≥8）才排船坞；舰队 ≤4、主力舰 ≤2；2,700 帧出击，<30% HP 回船坞 |
| 飞碟吸矿/断电（默认开启） | `kd_disk_raid` / `disk_should_return` / `disk_wing_cap` | 尤里 ≥3 架飞碟优先攻击可见可 drain 的 POWER/REFINERY，单次 sortie 只下一次攻击命令；2,700 帧、损失 ≥35% HP 或目标死亡返航；翼上限 8 |
| 支援单位与 GGI 滞回（默认开启） | `support_wanted` / `kd_support_standoff` / `ggi_deploy_wanted` / `ggi_undeploy_wanted` | 苏军雷达+8 装甲后 ≤2 辆 V3，盟军实验室+6 装甲后 ≤2 辆幻影，尤里实验室+8 装甲后 ≤1 辆磁电；支援车近敌向基地退 6 格；GGI 敌机 ≥2 或敌机+地面威胁时部署，空情/地面威胁清零 ≥900 帧后撤收 |
| MCV 工厂/出口/搬迁保护 | `owned_on_map` / `kd_vehicle_exit_watch` / `relocate_move` | 只把 OnMap 的 MCV 当在图上；战车成品 Ready 持续 ≥600 帧时卖覆盖出口格的最便宜建筑或驱散出口单位；工厂足迹内等待出口轨道；多 MCV 搬迁选最靠近旧建造场者；扩展落点避开记忆中的敌方情报/兵力峰值格 |
| 矿田测量时机 | `ore_scan_due(frame, last)` / `ore_cells_for_max_cap(d)` | 2,400–15,000 帧，每 3,000 帧一次；每次访问推进一页（32 个矿格），达到上限所需矿格数（默认 101）即停 |
| 矿车不足建卖兜底 | `resell_eligible(view, d)` | 非尤里、精炼厂达上限、有效矿车 < 战争工厂目标、矿车 < 硬上限、资金 ≥2,000、建造队列空闲 ≥240 帧、无在建/在卖临时厂 |
| 守家召回半径 | `defend_recall_radius2(threat, near_units)` | 常规 30 格；威胁 ≥4 或（威胁 ≥2 且家边无防守单位）时全图召回 |
| 地面波次投入 | `wave_send_count(ready, threat_near)` | 常规留 1/4 在家；基地可见威胁 ≥2 时留 1/2；至少投入 1 辆 |

### Arbiter（通道仲裁）

**建造通道**优先级（`choose_build`）：

1. `BuildIntent::Power`：低电/电力余量不足且电厂 < 14 时，电厂闭环永远优先（含取消非电厂在建项）。
2. `BuildIntent::Plan(slot)`：`build_order` 中第一条未满足的步骤。
3. `BuildIntent::Resell`：精炼厂不足时的建卖兜底（规则命中时才请求）。
4. `BuildIntent::Idle`。

`kd_build` 收集候选后交给 `choose_build` 分支执行。步兵/车辆队列仍按现有 JIT 执行器运行。

**单位命令通道**：`OrderOwner` 优先级为 `Recovery(50) > Bridge(45) > Defense(40) = Strike(40) > Escort(20) > Scout(10) > None(0)`；`OrderLease { handle, owner, until }` 记录单位所有权与到期帧，运行时表在 `operations/orders.rs`（48 槽静态数组，键为 Techno handle）：

- `defense`：对集火 AA 与守家召回的地面单位调用 `lease_claim(Defense, 300/360 帧)`；发令前检查 `lease_can_claim(Defense)`。
- `strike`：地面波次选单位时检查 `lease_can_claim(Strike)`，发令成功后 `lease_claim(Strike, 600 帧)`；空军暂不租用。
- `bridge`：炸桥选单位前检查 `lease_can_claim(Bridge)`，`ForceAttackCell` 成功后 `lease_claim(Bridge, 300 帧)`；CABHUT 捕获使用工程师预留，不抢高优先级 Defense/Recovery。
- `squad`：派遣护矿后 `lease_claim(Escort, MAX_TASK_FRAMES)`，释放时 `lease_release(Escort)`；候选选择不做租约过滤（消融中过滤让 `all` 由平局转败）。
- `expedition`：侦察狗走航点前检查 `lease_can_claim(Scout)`，移动成功后 `lease_claim(Scout, 300 帧)`。
- `Defense` 与 `Strike` 同为 40：严格 `Defense > Strike` 会让 Death1 掉到 1/4 存活，严格 `Strike > Defense` 会让 `all` 由平转败；同级允许互相覆盖，保持原有同 tick 先后语义，同时低优先级 `Escort`/`Scout` 无法抢占高优先级租约。`lease_arbiter=false` 可整体关闭（消融显示关闭后 Death1 4/4 对 3/4、Death7 4/4 对 4/4，但 roulette ops 峰值回升到 415k 的旧路径；当前默认开启）。

## 每次访问怎么执行

1. `lib.rs` 保持初始化、每 15 帧访问、拒绝事件三类 Wasm 回调。`runtime` 检查本席、难度和阵营；同一次访问只进一套策略。
2. `adapter::observation` 区分「建造场不存在」「有句柄但坐标不可用」「在图上」。`strategic` 将其分别映射成恢复、等待、常规运行。后两者不得误进丢基地恢复。
3. 常规访问继续按既定顺序处理步兵、工程师/侦察、车辆/飞机、建筑、守家、空陆出击。保留线程无关的顺序、按帧冷却、产线在途等待和原来的队列 Ready 收货。每次新增扫描前先核对既有观测是否够用。
4. `world_model` 不下令。活跃目标查询必须在本席视角显式组合 `Visible` 与敌我关系；只记住的坐标只能用于之后的移动，不当作仍然活着的实体。24 槽历史扇区表目前仍主要由兼容策略使用；活跃路线保留原来的最近敌方建筑坐标。
5. 所有 `House::order` 通过 `adapter::commands` 顺序提交。该边界复用 SDK/宿主的玩家指令校验，不重复扫描、不改变同帧排序，不把入队成功当作执行成功。拒绝反馈仍由 `adapter::feedback` 处理。
6. 开局默认：苏军与尤里电厂 → 兵营 → 精炼厂 → 战争工厂（苏军并出单只侦察狗探雾）；盟军保持精炼厂优先；精炼厂数量受基地 28 格内可见矿格上限约束；每精炼厂最多 4 辆矿车，矿车不足且条件满足时用建卖精炼厂兜底；尤里矿场总数目标 20（展开 YAREFN 与移动 SMIN 统一计数），移动 SMIN 上限 3。
7. 守家与波次：基地受威胁时守家按 `defend_recall_radius2` 决定 30 格或全图召回，地面波次按 `wave_send_count` 决定保留比例；单位命令通过 `orders.rs` 租约表记录 owner 与到期帧。
8. 矿车后勤：`kd_harvester_logistics` 每 600 帧在 tick 末尾运行（`budget_left() > 250_000`），标准矿车与移动 SMIN 同格空闲 900 帧后使用开局调查缓存的矿格（最多 16 格）重新下达采集或返回最近矿场/基地；legacy `kd_harvester_bridge` 仍在原 150 帧相位独立处理桥面卡住，使用分离的 `HARV_IDLE_*` 状态。
9. 基洛夫编队：`kd_soviet_air` 在翼规模 ≥4 时按可见敌建筑分配 2D 槽位并逐机 `attack_move`（沿途轰炸），首次编队强制整翼，之后只派未在 `Mission::Attack` 且无在途任务/已到达/超时的 Kirov；64 槽分配表记录句柄、目标与帧，建筑减少时自动重分配到剩余建筑；探雾时使用 `push_cell` 2D 网格；翼 <4 保留原直攻集火。
10. 地面持续攻击：正常波次记录已投入单位（`KD_WAVE_UNIT` 96 槽，每次发波按存活坦克压缩）与目标句柄（`KD_WAVE_TARGET_HANDLE`，探雾波为 0）；每个 300 帧进攻访问若本 tick 未发新波，则在上次可见建筑目标已死亡时，从已收集地面单位中选已投入、非 `Mission::Attack/AttackMove/Move`、距基地 >25 格、可取得 `Strike` 租约的幸存者，达到 4 辆且距上次持续攻击 ≥600 帧后重新 `kd_pick_enemy_building` 选下一可见敌建筑并继续 `attack`；无可见目标时返回，探雾仍由正常波次负责。
11. 多基地扩展：`ECO_EXPANSION_ON=true`，`runtime` 仅在存在扩展状态或刚排产 20,000 帧内且 ops 预算 >300,000 时每 150 帧调用 `expansion_move`；`kd_expand_strong` 只在 35,000 帧后且基地稳定、工厂空闲窗口有 ≥3,000 资金时排 MCV（苏军先排服务车厂）；MCV 用 `owned_on_map` 过滤工厂 limbo，在工厂足迹内等待 Unload 出口轨道，目标避开记忆敌情/兵力峰值格，抵达 d2<=4 后先驱散护航再部署；战车出口持续堵塞时清障；搬迁多 MCV 时选最靠近旧基地者。
12. 炸桥修桥：`kd_bridge_doctrine` 在每次访问最前面、工程师任务之前运行（600 帧节流，预算 ≤300k 跳过）；扫描可见 `OnBridge` 敌群（低桥回退 `BridgeDeck==2`），满足 `blow_bridge_wanted` 时用可取得 Bridge 租约的单位 `ForceAttackCell` 桥面并记 `blow bridge deck enemy N count N`；否则按冷却/风险门控选空闲工程师捕获最近可见中立 CABHUT，完成判定接受 Owner 变更或工程师被小屋消耗，日志 `engineer bridge repair dispatch count N hut 1 at x,y` / `bridge hut repaired count N`；`VisibleBridgeNeedsRepair` 不可用时回退 `own_deck/BRIDGE_BLOWS`。
13. 战术扩展：`kd_support_standoff` 每 300 帧让近敌且静止的支援车向基地退 6 格（预算 >250k）；`kd_naval_sortie` 每 2,700 帧让健康舰按 Strike 租约 attack-move 可见敌建筑/新鲜情报点、<30% HP 伤舰回船坞；尤里 `kd_disk_raid` 在 `kd_air_strikes` 内执行吸矿/断电 sortie，2,700 帧/损失 ≥35% HP/目标死亡返航；`kd_deploy_ggi` 用 900 帧滞回部署/撤收；`kd_train`/`kd_train_other` 接入支援车、飞碟上限 8 与海军接船/排产，`kd_build` 末尾尝试船坞；地面波次携带 SUPPORT 但门槛仍按加入前 `armor_n`。

## 下一轮改什么

| 顺序 | 新能力 | 推进条件 |
|---|---|---|
| 1 | 已完成（第十五阶段）：基地转移/选址/多基地安全启用（`ECO_EXPANSION_ON=true`，强经济安全门控；MCV 工厂出口/落点/搬迁根因修复；标准矩阵逐项不变，2v2 富余局成功部署第二建造场） | 后续可补苏军长局扩展验证；标准矩阵不劣于当前基线（1v1 胜局、all/yuri 平局、Death1 4/4、Death7 至少 3/4、Roulette WIN） |
| 2 | 已完成（第十六阶段）：炸桥修桥、海军/飞碟/支援/GGI 战术与 `tools/ironmarshal_tactics.py` 战术测试工具（6 case PASS；标准矩阵 1v1 五胜两平、Death7 转平、全部 ops <400k） | 后续在真实长局/回放确认桥与海军视觉收益；标准矩阵不劣于本轮基线 |
| 3 | 寻路闪烁验证与按地图 profile（基地附近矿格、出生点距离、玩家数）选择开局/经济 Plan 变体 | 先用用户试玩确认 Bot 侧重发根因修复后视觉闪烁是否消失，仍有则抓回放定位引擎/渲染；地图 profile 用 `WorldView` 的 `ore_cells`/出生点等已有信息参数化，不读隐藏信息 |
| 4 | 在已有可见情报上输出带年龄、样本数和可信度的兵力/经济估计；触发器增加冷却与超时字段；离线优化首批整数参数 | 先只读诊断，不重复扫敌，不拿记忆伪装成实时事实；复用 `sim-bench` 批量对比与 `--ai-report-dir` |
| 5 | 已完成（第十四阶段）：敌情扫描类型元数据缓存；已完成（第十六阶段）：合并引擎标准矩阵 ops 峰值压回 400,000 目标内（最高 Death1 394,987，PowDrKeg 359,325、Roulette 374,008、Death7 324,380）；战术套件 navy 在 94 物体水图 417,177 使用 450,000 case 上限 | 保持标准矩阵逐项不变；后续可定位 navy 最大 ops 访问 |

## 验收与兼容约定

- 重构不追求不同 Wasm 的 `final_hash` 相同：引擎将模块身份与状态纳入哈希。比较结束帧、胜负、各席建筑/单位损失和开支；同一份 Wasm 重复运行或换线程时才要求哈希相同。
- `bot_audit` 每席全零、`stopped=no`、`domains=0xf`；500,000 ops 是引擎硬上限，标准矩阵沿用低于 400,000 的较严验证目标。第十六阶段标准矩阵 ops 最高 394,987（Death1，低于目标 5,013；PowDrKeg 359,325、Roulette 374,008、Death7 324,380、yuri 299,084）；战术套件 navy 因 94 物体水图峰值 417,177 设 450,000 case 上限，其余 case ≤400,000；无 Bot 的 `flat120` 要求 `ironmarshal_sim=0`、`final_hash=a8370c05ed20e6de`（合并上游 `baaedbb12b` 后的引擎基线）。
- 纯逻辑单测：`strategic/decision.rs` 3 项、`strategic/plan.rs` 11 项、`policy.rs` 3 项、`tools/tests/test_ironmarshal_tactics.py` 5 项通过；构建 `cargo build --locked --release` 通过。
- Bot 保存区布局由 Wasm 决定，不拿新 Wasm 替换运行中的旧 Wasm；多人参与者应使用同一份二进制。新旧 Wasm 不是可直接互换的存档状态格式。
- 当前验收用例和结果见 [AI 2.x 验收记录](AI-2.0-VALIDATION.md)，旧设计、实验和规则表不再当作活动规范，归入 [Achieve](Achieve/)。
