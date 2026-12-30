# IronMarshal ai-bot 路线决策包

状态：2026-12-26 摸底（上游同步后代码为准）。决策体系见
AI-DESIGN.md（三层架构、算法选型、真实指挥借鉴）；本文件只
定实现路线：Wasm 座位 bot vs ra-arena C++ 外部进程 bot。
Logan 已决定寻路机制保持默认关（游戏内开关 opt-in）。

## 结论先行

推荐 **Wasm-first**：座位 bot 是游戏内遭遇战电脑座位，与
IronMarshal 的目标形态（玩家在普通对局里选一个更聪明的电脑）
一致；观测/命令面足够支撑三层决策；确定性、存档、回放、
联机一致性由引擎现成机制兜底。ra-arena C++ 路线适合天梯
竞技与离线算法竞赛，进不了普通遭遇战，作为第二阶段可选
移植目标，不作为主线。

## Wasm 座位 bot 现状（同步后实查）

来源：`docs/en/wasm-modules/guide.md` Bots 节、
`bot-tutorial.md`（含完整示例 bot）、`src/sim/ext_modules/`
（含 recorded bots）、`crates/wasm-ext/`。

- 挂入：`.wasm` 放设置目录 `Bots/`，遭遇战每个电脑行在
  Easy/Normal/Hard 后列出可选；自己选 Observer 可观战
  bot 对打；启动器可用 `spawn.ini` 座位。无头验收有
  `vera20k-play` 与 `sim-bench --bot N=FILE`，日志含
  `bot_audit`（AddMoney/作弊开关审计）。
- 座位语义：`SeatHouse` 给出所控 house；开局四个
  `ControlDomains`（Production/Forces/Abilities/
  SuperWeapons）全归 bot，游戏自带 AI 不运行；bot 可把
  某个域交还游戏 AI（如只管战略、超级武器交回）。
- 观测面：读全图（引擎不隐藏迷雾外信息），公平靠自限：
  `Visible`（对象当前可见，含迷雾/隐形）与 `Revealed`
  （格子已探开）两个 viewpoint 属性诚实回答。`find`
  分页查对象/格子，可按 owner/type/near/属性过滤；
  工厂状态、队列、建筑 Ready、Placeable（按 house 视角）
  等 house/格子属性齐全。公平约定靠 bot 作者自觉 +
  bot_audit 审计作弊开关，引擎不强制。
- 命令面：`house.order(...)`——deploy_mcv、
  queue_production、place_ready_building、take_product、
  move_to、attack_move、attack、guard、stop、set_rally、
  sell、launch_super_weapon；另可设自家单位 `Mission`。
  上限 256 条 house orders/帧、4096 unit entries/帧、
  单条最多 64 单位（`ORDER_UNITS`）。只能命令自家 house；
  AddMoney/InstantProduction/IgnorePrerequisites 是
  trainer 式作弊面，正式 bot 不用，审计可见。
- 预算：每 bot 500,000 ops/帧、32 MiB 内存，全 bot 同
  规格；15 帧/秒，`on_frame!(every=N)` 分摊；
  `get_many` 批量读。超预算/trap 则全机同帧停 bot，
  游戏 AI 接管该 house，对局照常打完——失败模式友好。
- 确定性/存档/联机/回放：每台机器跑同一 bot 字节锁步，
  联机启动按 SHA-256 校验文件一致，不一致拒局；模块
  内存进存档，读档续跑；内存哈希每帧查 1/15，15 帧内
  暴露分叉；`random()` 为模块自有种子流，无时钟；
  recorded bots 可把 bot 操作录制后在任意座位顺序回放
  （`src/sim/ext_modules/recorded.rs`，经正常 host
  通路应用，不额外授权）。
- SDK：独立仓库 YuriPlanet/wasm-sdk，TypeScript
  （AssemblyScript，`npm create vera20k -- --kind bot`）、
  C#（.NET 10，`dotnet new vera-bot`，模板 0.1.0）、
  Rust（wasm32-unknown-unknown，`examples/rust/`）三语；
  示例含盟军/苏军座位 bot（展开 MCV、采矿、进攻）。
  API 为 0.x 预览，名字/编号在 1.0 前可能变——跟随
  上游同步时需复查。C++ 无官方 SDK 路径（理论可
  clang 编 wasm，但无绑定层，不推荐）。
- 与原版 AI / VERA Commander 关系：座位 bot 完全替换
  该 house 的游戏 AI（ControlDomains 全持时）；可按域
  混搭（如 bot 管 Forces、游戏 AI 管 Production）。
  VERA Commander 是引擎内指挥官（透雾、运输规划等仍在
  演进），与座位 bot 是替代关系而非叠加关系。

## ra-arena C++ 路线现状

来源：2026-12-24 摸底（HEAD b91bfb84）+ 2026-12-26
公开检索（仓库仍有活动，2026-12-19 有 issue）。

- 形态：C++20 外部进程，经 stdin/stdout JSON Lines
  协议 v2 与 .NET Arena 通信，SDK 单头文件
  `ra_arena_bot.hpp`，选手实现 `decide(view)`。
- 观测：本席视角带迷雾 BotView，上限 1 MiB；命令每步
  最多 128 条；`march`/`march_path` 只能给目的地与
  2–6 途经点。逻辑 45 帧/游戏秒，决策间隔默认 16 帧，
  每步 CPU 预算示例 600ms。
- 生态：天梯排名、回放状态哈希校验
  （`ra-arena-vera verify --replay`）；vendored
  VERA20K 为 v0.5.0，落后当前上游，同步成本在对方。
- 根本限制：外部进程进不了普通遭遇战/LAN 对局，玩家
  无法在游戏里选它当电脑对手；与 IronMarshal 寻路
  机制（游戏内开关）不在同一运行环境，contested/ETA
  等状态无从读取。

## 对照 AI-DESIGN 三层需求打分

5=足够，3=可用需绕，1=不够。

| 需求 | Wasm 座位 | ra-arena C++ | 说明 |
|---|---|---|---|
| 战略评估数据 | 5 | 3 | Wasm 全图读+Visible 自限，影响力地图可算；arena 迷雾观测 1MiB 上限 |
| 战术微操粒度 | 4 | 2 | Wasm attack/move/guard/Mission+256 条/帧，集火/后撤可做，阵型靠分组下令；arena 128 条/步+16 帧间隔，微操迟钝 |
| 经济管控 | 5 | 3 | Wasm 生产队列/放置/rally/sell 齐全，Placeable 视角查询；arena 命令面较粗 |
| 危机预警 | 5 | 3 | Wasm Visible 敌军集结可算影响力梯度；arena 迷雾内可见才知 |
| ETA/拥堵接口 | 2 | 1 | 两边都读不到寻路层 contested/预计通过/改道代价（实查 wasm 面无此属性）；Wasm 在引擎内，可加只读属性接口，arena 无此可能 |
| 普通对局可用 | 5 | 1 | Wasm 遭遇战座位；arena 外部竞技 |
| 确定性/回放 | 5 | 4 | Wasm 锁步+存档+recorded bots；arena 回放哈希校验 |
| 公平可审计 | 4 | 5 | Wasm 靠自限+audit；arena 迷雾强制 |
| API 稳定性 | 3 | 3 | Wasm 0.x 预览演进中；arena vendored 旧引擎 |

## 引擎侧需补的接口（Wasm 路线，阶段 3 前）

bot 目前读不到 IronMarshal 寻路状态。按时抵达/危机处理
需要引擎加只读 viewpoint 属性（opt-in 机制开启时有值，
关时为 0/无，兼容指纹已覆盖机制开关）：

- 瓶颈段 contested 状态与当前方向/等待规模（按格或按段查询）；
- 出口拥堵程度（集结点/工厂门口密度）——不屯兵节奏也用得上；
- ETA 估算入口：给定单位组与目的地返回预计通过时间与
  改道代价差。最小版可先只给 contested + 拥堵密度，
  ETA 由 bot 用距离/速度自算。

这些是只读观测，不改变模拟语义；加属性需登记 ABI 并
跟随上游同步复查。阶段 1/2 不依赖它们。

## 推荐路线与理由

Wasm-first，Rust 实现（与引擎同语言、SDK 示例最全、
确定性整数运算方便）。理由：目标形态一致（游戏内电脑
座位）、三层需求打分全面领先、失败模式友好（bot 停
了游戏 AI 接管）、验收通路现成（sim-bench --bot、
vera20k-play、bot_audit）。ra-arena 保留为算法成熟后
的可选移植（决策核心与观测/命令适配层分离，移植只换
适配层），不进主线里程碑。

## MVP 规格（第一个 bot）

只做经济 + 战略骨架，不做微操：

- 展开 MCV、按建造序建电/兵营/矿场/重工、采矿、
  扩张分矿（效用选点：矿量、距离、威胁）；
- 不屯兵硬规则：库存战斗单位达阈值或出口拥堵达阈值
  → 进攻（attack_move 到效用选定的目标：敌矿/电/
  生产建筑）或停产转科技；生产比例按可见敌构成调整；
- 战略模式 HFSM：扩张/进攻/防守，局部兵力对比决定
  压上或撤回集结点；预备队留守比例可调；
- 公平自限：只用 Visible/Revealed 信息决策，不用
  AddMoney/InstantProduction/IgnorePrerequisites
  （bot_audit 全零验收）；
- 确定性：整数/定点运算、模块 random 流、权重常量
  集中一处可调。

验收场景：

1. sim-bench --bot 无头对局 vs 游戏 AI（Easy/Normal/
   Hard 各若干种子）：胜负、屯兵峰值、首次进攻时间、
   出口拥堵时长；
2. 15v15 屯兵复现局：多 bot 座位混排，家中屯兵与
   长期不进攻是否消失（与 VERA AI 截图场景对照）；
3. 预算：ops/帧峰值不超 500k，bot 不停机；
4. 存档/读档续跑、recorded bots 回放一致。

里程碑拆分：

- M5a 骨架：座位接入、建造序、采矿、达标进攻（MVP）；
- M5b 经济深化：扩张、构成调整、矿区防御、科技节奏；
- M5c 战术微操：编组站位、集火、残血后撤、局部进退；
- M5d 危机与 ETA：引擎只读接口（contested/拥堵）+
  主基地提前转移、按时抵达改道/分兵。

## 风险

- Wasm API 0.x 预览：上游演进可能改名/改编号，靠
  上游同步节奏跟随，bot 代码隔离 SDK 适配层；
- 公平自限靠自觉：开源后玩家可能质疑透雾，靠
  Visible/Revealed 纪律 + bot_audit + 代码公开自证；
- 15v15 规模预算：30 个 bot 座位时每 bot 500k ops
  的总 CPU 压力需实测，决策分摊（every=N、分区轮转）
  必须从第一天做；
- VERA Commander 演进：上游指挥官变强会抬高对比
  基线，验收对手以当期游戏 AI 为准并记录版本。
