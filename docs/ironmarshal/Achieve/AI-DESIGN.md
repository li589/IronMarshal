# IronMarshal AI 决策体系设计

状态：设计草案（2026-12-26）。ai-bot 实现路线（Wasm bot vs
ra-arena C++ bot）尚未拍板；本文件只定决策体系本身，与路线无关。

## 背景

VERA AI 在 15v15 对局中出现系统性问题：敌友双方都在家中和
地图固定点屯兵，移动堵车，且长期不进攻。诊断结论：屯兵不
进攻是 AI 策略问题，堵车是寻路问题被策略放大。

- 红警 2 原版 AI 是剧本式：触发器 + 队伍脚本，预先写好
  “凑齐某队、攻击某目标”，条件满足才执行，凑不齐就原地等，
  打不过不退，目标被围不改道。它没有“现在该不该打”的判断。
- 红警 3（SAGE 引擎）AI 是决策式：战略层评估兵力/经济/地图
  控制决定进攻/防守/扩张并选目标，有 AI 性格；战术层编战斗群，
  局部兵力对比决定压上或撤退，残血后撤、空军补弹；经济层扩张
  分矿、按对手构成调整生产。它会侦察、骚扰、绕后、集火。
  它的傻是“判断错了”，红警 2 的傻是“根本没在判断”。

IronMarshal 的 ai-bot 目标是给红警 2 补上决策层。寻路层已备
好桥方向锁、车队让行、优先级、拥堵定价与 contested 状态上报，
bot 指挥的部队走得动，决策才有意义。

## 三层架构

### 战略层（分钟级）

- 局势评估：双方兵力、经济、地图控制、科技进度，决定模式：
  进攻 / 防守 / 扩张 / 撤退换家。
- 意图下达：给战术层的是任务意图（“拿下东矿”“守住桥头”）
  和时限，不给每一步走位。
- 按时抵达：给部队下的是“何时到哪”而不只是“去哪”。预计
  到达时间（ETA）计入拥堵与瓶颈状态（寻路层上报 contested、
  预计通过时间、改道代价）；卡路上则改道或分兵，中途遭遇
  伏击则评估打、绕或等援军。强过 / 改道 / 分兵是战术指挥
  决策，寻路层只报状态并执行，不自作主张改道。
- 危机处理：威胁预警基于敌军集结方向与兵力估算。守不住时
  提前打包主基地（MCV）转移、卖建筑止损、部队掩护撤退。
  判定标准是预计损失，不是建筑已经残血——原版脚本“残血才
  开走”是典型病灶。
- 预备队：不把全部兵力压一波，保留预备队应对伏击与危机。

### 战术层（秒级，微操主场）

- 编组与站位：坦克前排、防空居中、远程后排，移动中保持阵型。
- 交火微操：集火高价值目标、残血后撤维修、射程拉扯、空军
  打完一轮即走不悬停挨打、工程师/间谍偷家路线。
- 局部兵力对比：打得过压上，打不过且战且退拖时间等援军；
  敌我争桥时执行战略层选定的强过/改道/分兵方案（先头部队
  占出口再放行、远程压制、等待部队散开）。
- 显式命令优先：玩家（或上层）显式攻击命令永不被寻路/停火
  机制覆盖，这是已定的语义边界。

### 经济管控层

- 生产与进攻节奏挂钩：屯兵达标就进攻或停产转科技，不无限堆
  兵堵死自家出口。生产有部队总量与出口通畅意识。
- 扩张与矿区防御：分矿时机、矿车被骚扰时派护卫、电厂冗余。
- 构成调整：根据对手构成调整生产比例（对手出空军补防空，
  对手堆坦克补反装甲/空军）。

## 算法选型

原则：全部确定性、可解释、权重可调。同一局面同一决策，
便于回放校验、bench 回归与开源调参；不引入不可复现的黑箱。

- 战略层：分层有限状态机（HFSM）定模式（进攻/防守/扩张/
  撤退），效用系统（utility scoring）选目标（打矿/打电/
  打生产/打部队按收益、距离、风险、时间压力打分），影响力
  地图（influence map）做危机预警、进攻路线选择与主基地
  提前转移判定（敌方影响力逼近基地且我方局部兵力不足以
  抵挡时触发转移，而不是等建筑残血）。
- 战术层：行为树编排微操（集火、残血后撤、阵型保持、
  且战且退），效用系统选集火目标（价值、血量、射程内
  可达性、威胁度打分）。
- 经济层：规则 + 效用。生产比例按对手构成打分调整；
  不屯兵节奏用规则硬约束（库存兵力/出口拥堵达阈值则
  进攻或停产转科技）。
- GOAP / HTN：只借任务分解思想（战略意图分解为战术任务），
  不做完整规划搜索——搜索空间与确定性成本不划算。
- 蒙特卡洛：只适合局部交火评估（如小规模接战胜负模拟），
  不做全图决策。
- 强化学习：不用。训练成本高、确定性与回放校验困难、
  不可解释、开源后行为不可控，与本项目约束冲突。

## 真实指挥架构借鉴

借结构，不借官僚：

- 任务式指挥（Mission Command）：上级给意图和目标，下级
  自主决定执行方式。战略层定意图，战术层任务式执行。
- OODA 循环分层：观察-判断-决策-行动，每层有自己的周期
  （战术秒级、战略分钟级），不用一个大循环管全部。
- 参谋分工：情报（敌情评估）、作战（计划）、后勤（经济/
  补给）分开算，再汇总决策；每层可独立 bench 测试。
- 预备队与纵深：应对伏击与危机的兜底，不全军压上。
- 后勤先行：矿车安全、扩张节奏、电厂冗余先于进攻规模；
  屯兵不进攻本质是后勤与作战脱节。

不借的：过多层级带来的决策延迟（AI 没有人的沟通成本，
三层足够）；僵硬的预先计划（必须滚动重评估）。

## 与寻路层接口

- 寻路层上报：瓶颈 contested 状态、预计通过时间、改道
  代价、出口拥堵程度。
- 指挥层下达：目的地、时限（ETA 要求）、优先级
  （矿车 > 攻击 > 移动，已有 priority 机制）、强过/改道/
  分兵的选择。
- 边界：寻路层不改战略路线、不覆盖显式攻击命令；定价
  分流是否允许绕开进攻路线是语义决策（默认候选为只数
  友军定价，保进攻意图），矩阵数据见
  VALIDATION-2026-12-26-M4G.md。

## 落地顺序

1. 经济 + 战略骨架：不屯兵、会进攻、会扩张——15v15 体验
   差距最大的一块。
2. 战术微操：编组、集火、残血后撤、局部进退。
3. 危机处理与按时抵达：需要寻路层状态接口，与兼容身份
   （联机同步）一起设计。

## 路线未定

- Wasm bot：游戏内插件，遭遇战电脑座位，沙箱、每帧算力
  与命令数上限，可读全图、公平靠自限，API 预览期且上游
  仍在演进（同步后需重新摸底）。
- ra-arena C++ bot：外部进程选手，迷雾观测、决策间隔与
  命令上限，有天梯排名。
- 推荐 Wasm-first（与游戏内 AI 座位目标一致），Logan 尚未
  拍板。决策体系与路线无关，可先行设计与 bench。

## M5e 战术打法包（真人式打法，规划）

Logan 2026-12-26 批准写入。原则先行：**避免聪明反被聪明误，
不能盲用**。每种打法都是有前提的工具，不是默认行为；常规
抱团进攻（M5b 已验证能赢）永远是保底基线，打法包只在效用
账算得过来时叠加。

### 打法清单（实现层级与前提）

- **伏击偷袭**（战术层）：在敌军必经之路（桥口、矿区通道）
  预置部队，敌进入射程才开火。前提：侦察确认敌军路线与
  构成（无情报不用）、伏击点有退路、兵力足以一轮打残。
- **分兵包围**（战略+战术层）：主力正面牵制，偏师绕侧/绕后
  切断退路或打生产。前提：总兵力占优（分兵后每路不被
  逐个吃掉）、绕行路线已侦察、两路到达时间差可控（ETA）。
- **英雄兵种作战**（战术层）：高价值单位（英雄、超武载具、
  精英）单独编组，优先保命、集火掩护、残血必撤。前提：
  英雄已出且存活、掩护部队足够；英雄损失即打法终止。
- **诱敌深入**（战术层）：佯退把敌军引进防御建筑/伏击圈。
  前提：我方防御纵深已成型、诱饵部队速度占优能脱离、
  敌军构成适合被防御消耗（非远程拆塔型）。
- **围魏救赵**（战略层）：敌军压境时不回防硬拼，转攻敌
  基地/矿区迫使其回援。前提：我方进攻部队已在敌方附近、
  基地能撑到敌回援（预计损失可接受）、敌基地防御薄弱
  已侦察确认。
- **围点打援**（战略+战术层）：围攻敌扩张点/分矿，不急于
  攻下，伏击其援军。前提：围点兵力足以压制守军、援军
  路线可预测且已侦察、围点部队补给/轮换跟得上。

### 防盲用护栏（写死）

1. **效用门槛**：每种打法启用前算账，预期收益（击毁价值、
   地图控制、迫使敌回援的时间）> 风险成本（预期损失、
   机会成本、失败后局面）才启用；算不清不用。
2. **兵力/情报前提**：无侦察确认敌军路线/构成，不用伏击、
   围点；兵力不占优不用分兵包围；前提不满足自动降级为
   常规打法。
3. **失败退出条件**：敌不上钩超时放弃（伏击/诱敌设时限）、
   被识破或前提被推翻（敌构成与情报不符）立即转常规进攻
   或撤退，不恋战、不加码。
4. **频率上限与随机化**：同种打法有冷却与单局次数上限，
   触发时机/地点随机化，防被对手（尤其真人）摸透反制。
5. **保底预备队**：任何打法不全压，预备队比例下限不破；
   打法失败时预备队能守住基地与矿区。
6. **基线对比保留**：打法包开启后与常规打法同场景对比
   （胜率/交换比/花费），不劣于常规才保留；劣化即回退
   该打法并记录，M5c 微操消融（编队拆单、集火追残血、
   撤退丢势头均劣化）即此护栏的先例。

## Squad 级战术与战区划分（2026-12-26 补）

兵法打法是 squad 级任务调度，不是逐单位微操：簇内
attack-move 抱团（M5c 消融证明打断抱团负收益），指挥层
只决定每个簇去哪、何时触发、何时退出。骚扰队、空军编队、
防守队、主力波次都是 squad，各带意图/时限/退出/冷却。

战区划分按效用决策，输入为地图尺寸、矿点数、通道数、
兵力规模：大图分战区（矿区/通道/基地），每区一个 squad
负责；小图不分战区，只保留主力+骚扰簇——拆散会被逐个
吃掉（M5c 教训）；兵力不足时自动合并战区、收缩防线，
兵力恢复再拆分。影响力地图（M5d）是战区划分的计算工具：
敌我影响力梯度定战区边界与 squad 任务效用。

## Bot 分级（2026-12-26 Logan 批准规划）

IronMarshal Bot 分四档，分级只调参数、不作弊：各档
`bot_audit` 全零一致，不加钱、不透雾（Visible 自限不变）、
不改生产规则，强弱只来自决策参数与打法开关。

| 档 | 定位 | 参数方向 |
|---|---|---|
| 简单 | 新手陪练 | 进攻阈值高、反应慢（决策降频/冷却长）、不用打法包、经济放慢（矿车/扩张保守） |
| 普通 | 当前版 | M5e 定版参数与打法包 |
| 困难 | 进阶对手 | 阈值低、打法包全开、构成调整积极、波次节奏快 |
| 铁帅 | 全功能真人节奏 | 困难参数 + 战区划分/危机/ETA 全开、反应最快、打法频率上限放宽（护栏不破） |

实现方式（已查引擎）：座位 house 的 `Difficulty` 属性 bot
可读（0 easy / 1 normal / 2 hard，`src/sim/ext_modules`
house 读面），房间难度即分级输入，前三档直接映射引擎
难度，无需多文件。第四档「铁帅」超出引擎三档：方案 A
困难难度即铁帅（普通映射 normal、简单映射 easy，玩家选
困难得到全功能版）；方案 B 单独发 `IronMarshal-Marshal.wasm`
（编译期档位常量），前三档仍走难度映射。落地时二选一，
默认倾向 A（单文件、房间 UI 现成），B 作为发布包可选件。
各档参数表集中在决策核心一处，逐档 bench 消融验收
（简单档须可被新手打赢、铁帅档不劣于普通档基线）。

## 多线作战实现（2026-12-27）

战区真分工：地图跨度由公开出生点直径实测（amazon 76→2 区，
Death 123→4 区），每条线按目标象限分配战区；front_cap 调度
同时活跃线数（小图/小军主力+1、分区 3、大军 4），每条侧线
发射过 40% 占用帽+预备队≥25% 护栏，mf_peak 计数峰值。
骚扰/双路门槛按团队局重标：双路改局部敌情影响力（全图敌力
1.4 倍在 4v4 永不触发）、侧翼目标新鲜情报或垂直佯攻偏移、
完整侧翼退出时汇合主目标；骚扰取预备队侧车辆、常规防守不
召回。实测峰值 2 线，空军线仍零触发（生产金钱门槛），
3 线同时未证。

## 开局专项（2026-12-27 Logan 设想，下一轮）

真人开局打法：无视野时用狗/尤里狂兽人跑图探图、捡箱子、
占领油田/医院等中立建筑、驻扎建筑；开局带坦克士兵驻扎或
探附近迷雾通常不起冲突；与敌人开局很近时抢占先机、快速
发展遏制扩张同步——建地堡快速爆兵、工程师偷 MCV/偷重工、
围墙战术。

现状缺口（2026-12-27 代码核查）：
- 侦察：只有进攻波次无可见目标时以公开出生点为 scout
  目标（scout_target/next_start）；无开局狗/狂兽人探图、
  无箱子拾取、无迷雾边缘巡逻。
- 中立占领：工程师只在桥修窗口占领 40 格内可见中立建筑
  （bridge_doctrine，名义桥屋）；油田/医院无专项优先级、
  无护送、无占领后驻防。工程师生产门槛晚（4500 帧节流
  保一）。
- 驻扎：bot 无 garrison 命令使用；宿主有 PassengerCount/
  TransportSpaceLeft 读面，命令面待查（Order 无 enter
  封装，可能走 Command 原始命令）。
- 近距离开局判定：出生点距离可算（next_start 已读
  waypoint）但未用于开局模式切换；无地堡前置/爆兵/
  偷 MCV/围墙分支。

优先级：①开局侦察单位+探图路线（情报是后续一切前提，
Visible 自限下收益最大）②中立建筑占领优先级（油田>
医院>桥屋）+工程师提前 ③近距离开局判定+地堡/爆兵
分支 ④驻扎命令面探针 ⑤工程师偷袭/围墙（高风险，
护栏+消融后置）。每项单独消融、多种子，不劣于常规
基线才保留。

### Opening implementation status (2026-12-27)

Implemented: scout (dog/brute/opening infantry, 3 legs,
contact return), crates (overlay name host fix, cap 8,
18-cell radius), neutral capture (priority oil>machine>
hospital>airport, bridge huts excluded, on-map engineer,
army>=22 gate from 4v4 ablation), close-start (<=52
cells: infantry cap +2, one defense), garrison code
behind Enter command (no candidate on tested maps),
engineer-steal probe (0 triggers). Deferred: wall
branch (no wall slot/playbook), garrison city trigger
validation, steal rush timing. Numbers in BENCH
"Opening playbook".

## 2026-12-27 试玩原则（Logan）

- 建造场数量有上限且与战略目标/地图大小挂钩：中小图最多 2 个建造场，大图（MAP_SPAN>=180）最多 3 个。造基地花钱最多 3-4 个封顶，省下的钱多造兵；不为占地而占地。
- 扩张 MCV 展开后必须跟进建造：分基地要有自己的电、防、产（POWER 1 / DEFENSE 2 / WAR_FACTORY 1 / BARRACKS 1 起步），裸基地等于送。place() 锚点随分基地缺口切换。
- 两基地不能挨在一起：扩张目的地/展开格距每个既有建造场 >=24 格（2026-12-28 base-region-aa 落地，含矿点/waypoint 回退/偏移展开/重试环，目的地被侵入则放弃重选；危机转移豁免）。防御塔按安全分级（前线8/ contested4/安全2，内陆倾斜造兵）；AA 下限只保留绕 hoard cap 的弱形态（管线记账/IFV 封顶/防空炮上限1/尤里表修正均消融有害回退，见 BENCH）。诊断叠加层：I 开关、U 在发布标记的 bot 座位间循环，渲染波次/建造场/转移/扩张/威胁/情报/集结标记与模式兵力（ASCII 标签，GAME.FNT 无中文）。
- 打仗成波次、不添油：兵线很长、单兵作战弊端大。波次出发前 idle 集结到 rally，reserve 均匀抽取留家（车辆也要留），盟友援军集结到最小规模（>=6）再上，骚扰/双路是成建制分队不是添油。
- 防守是体系不是塔数：电力余量要扛得住掉一两个电厂（margin cap 300、电厂分散放置），家里留坦克，援军集结再上，分基地有防，打进来 idle 单位立即索敌回防。
- 造兵目的遏制敌方抢地盘；分基地占位置是对的，但占了要守得住、用得上。

## Playtest issues 2026-12-28 (Logan) -- status

Fixed this round: shipyard in bridge pocket (open-water proxy, true
water-connectivity flood fill still TODO), bridge repair too timid,
MCV deploy delay, harvester mining at enemy base (intel-memory ore
penalty), nearby idle units not engaging (300-frame engage cadence),
scout fog exploration stopping early (18000 frames, 6 legs, 2
scouts; decisions still need fuller intel memory/inference -- only
enemy peak/intel cell + decay exist today), disadvantage loop
no-refinery money stall (sell non-essentials), no tanks home
(reserve composition), expansion yard naked (anchor power/defense),
ops stop in micro (budget gate).

Recorded, scheduled, not fixed: early-attacked seat collapses and
never recovers (situation assessment: when to pack MCV vs hold vs
sell-and-rebuild needs a recovery utility, not just crisis gates);
offense too rare and army use poor (wave timing/target utility does
not judge the enemy attacking army strength, waves dive into the
base interior and get surrounded -- needs local force ratio at
target + retreat/rally discipline); ally aid still piecemeal
(staging rally and proximity selection both ablated worse, needs
speed-grouped dispatch); power margin/dispersion ablated worse in
4v4 (towers going dark after plant loss remains a playtest risk,
needs placement-only or late-game-gated variant); true water
connectivity for shipyard/naval exit; intel memory/inference layer
(enemy economy/army estimate with decay, unseen-start inference).
Kept as-is per Logan: unit composition and aircraft vs refinery.

Playtest 2026-12-28 queue (counters exist: OPEN_SCOUT_ORDERS/
REACHED, OPEN_CRATE_DISPATCH/TAKEN, OPEN_CAPTURE_DISPATCH/
CAPTURED, BRIDGE_REPAIRS, idle regroup moved): own/ally units
blocking ore fields and refinery aprons (internal safe-zone
guard too dense), long-unrepaired bridges while army wants to
attack, scout dog barely moving / early units idle, shipyard in
meaningless water, base packing up too readily, crates and oil
derricks not taken proactively. Congestion needs micro and
bot-to-bot negotiation (yield, divert, bridge-deck negotiation)
-- scheduling item, not yet implemented. Ablated this round:
rally anti-refinery spread hurt Allied 1v1; opening/bridge/
shipyard package hurt 4v4 Death1 (53815 -> 36207) and Yuri.

## 2026-12-28 congestion lessons
- Re-order churn is a cost: regroup/staging orders that re-issue every 300f measurably lost fights; cohesion via single attack-move remains the baseline to beat.
- MCV move orders must reissue per tick; throttling stranded it.
- Neutral-building income is load-bearing in 4v4; bridge repair prioritizes the hut but must not stop capturing other neutrals.


## 规则清单（前置图，2026-12-28）

造什么必须先造什么、兵种/建筑/决策前提，集中在
`docs/ironmarshal/RULES.md`，代码镜像在
`bots/ironmarshal-bot/src/decision.rs` Rules table 段
（`prereqs_of`/`missing_prereq`/`reachable`/
`depot_insurance_wanted`）。决策查表：建造序改排最深缺失前置，
depot 保险按 MCV 可达性触发。新机制上线前对照规则清单的
决策死亡表：前置可达、门槛在指标实际区间、计数器齐全。
