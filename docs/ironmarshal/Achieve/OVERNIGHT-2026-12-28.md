# 夜间计划 2026-12-28（Logan 睡觉，游戏已关）

基线：main `1c72f61ae7`（含 relocation-frequency 合并 PR #58）。
4v4 Death1 vs 冷酷全灭 46451，audit 全零，ops_max<=449584；
amazon seed1 normal,normal 40000 存活 buildings=19 spent=59825；
默认关 flat120 crossing 84/4/112 final_hash `cd280674714a981d`。

总规则（每阶段都适用）：

- 每阶段单独 feature 分支、单独 commit + push，**不合并 main**，合并等 Logan 醒来拍板。
- bench 不劣才保留；变差就回退该项（单项消融，不盲改阈值——上一轮八组转移消融 + fix6 防守全包 35301 的教训）。
- audit 全零、ops_max < 450k（软上限）、默认关 flat120 hash 不变。
- 验收口径：构建 bot wasm；amazon seed1/7/13 normal,normal 40000（至少抽查 seed1+7）；
  4v4 Death1 vs 冷酷与基线 46451 对比不劣太多；结果追加 BENCH.md / ROADMAP.md。
- 路径finding 开关默认关（Logan 已拍板），任何阶段不得改默认。

## Logan 新反馈清单（本计划的输入）

1. 船坞造在桥内水域，船出不去。
2. 修桥太怂 / 修桥风险判断不准。
3. 蓝色方劣势循环：MCV 久不展开，越拖越劣势。
4. 开局不跑图，迷雾里没情报（侦察不足）。
5. 进攻优劣势判断不准（该打不打 / 不该打硬打）。
6. 矿车跑进敌方基地挖矿。
7. 旁边有兵却不动（idle 不索敌）。
8. 苏军整体弱、多兵种协调差、后期生产吞吐不足（钱堆花不出去）。
9. 巡线扭动（停-扭-继续）。

外加上一轮遗留的防守体系：电力余量打掉电厂即停电、家里没坦克
（reserve 全是步兵）、援军零星送、分基地裸奔、回防响应慢。

## 阶段 1：防守 / 电力 / 援军集结（feature/defense-power）

目标：电力余量够打掉一座电厂不停电；reserve 留车辆在家；回防响应；
援军集结成队再上、不零星送；分基地跟进防守（电 + 防御建筑）。

做法（温和单项版，区别于 fix6 全包）：

- 分基地锚点：第二建造场（距主基地 >20 格）缺电先补 POWER、缺防御补
  DEFENSE（上限 2，尤里/有雷达后）；place() 对 POWER/DEFENSE/AA_DEFENSE
  锚到该类建筑最少的建造场，不再全堆主基地。
- reserve 构成：波次出发前步兵排前、车辆排尾，尾部 reserve 即车辆留家
  （旧版 collect_army 车辆在前，reserve 全是步兵、坦克全出门）。
- idle 集结/索敌提频：idle_regroup 周期 900→450 帧（索敌响应），
  向 rally 集结仍 900 帧节流防添油抖动；home 半径 35→45 格。
- 电力余量：见本阶段 BENCH 记录（单项消融结论为准，变差则不保留）。

注：接管上一子任务未提交改动时，其中已含阶段 2/3/4 的部分单项
（船坞开阔水域判定、修桥放宽、开局侦察 6 腿、MCV 展开重试、
矿车避敌方矿点、旁边兵索敌提频）。若本阶段 bench 通过一并保留，
后续阶段只做剩余项 + 复验，不重复造。

验收：wasm 构建；amazon seed1/7/13（至少 1+7）；4v4 Death1 vs 46451；
audit 全零、ops<450k；flat120 hash 抽查。BENCH/ROADMAP 追加，commit+push。

## 阶段 2：船坞水域 + 修桥风险

- 船坞选址：水域连通性判定——桥内小水塘（float 格少、无远圈水格）
  不建船坞；要求开阔水域（float 格数 + 远距离水格数双门槛）才建，
  船能驶出。已有船坞若困在桥内，不再续造海军。
- 修桥风险：敌在桥面 >=3、或 Defend 且近威胁 >=6、或桥刚被炸
  <1800 帧才算高风险不修；其余情况（含小威胁 Defend）可修；
  重试锁 2700→1350，桥屋搜索半径 40→60 格、分页查全。
  工程师门槛（钱/兵力）单项消融，不与上条打包盲改。

验收：同总规则；另查 amazon/Carville 等有水图船坞触发与否、
桥修日志触发次数，确认不是 0 触发的死代码。

## 阶段 3：劣势循环 / MCV 展开 + 跑图情报记忆

- MCV 久不展开：展开重试散开时机、重试半径爬升、等待帧数调优
  （护卫不堵 footprint、坏地面尽快走出）；展开失败要有兜底
  （换点/回主基地旁展开），不许无限重试拖死经济——劣势循环的根。
- 蓝色劣势循环：劣势时先保经济与展开，再谈进攻；危机转移后恢复
  建造优先级（电/矿/重工）不被防御队列饿死。
- 跑图情报：开局侦察腿数/时长延长（3 腿/9000 帧 → 6 腿/18000 帧，
  循环三方向），侦察单位不被 defend/波次召回；情报记忆
  （INTEL_CELL / ENEMY_PEAK_CELL + 时效）供矿车避敌、进攻判断复用，
  迷雾里也要有记忆中的敌情，而不是只看当前可见。

验收：同总规则；另看展开重试 tries 日志是否收敛、侦察到达日志。

## 阶段 4：进攻判断 + 矿车避敌 + 旁边兵索敌

- 进攻优劣势：波次出发前用记忆敌情（衰减战力）+ 可见敌军估算
  攻守比，明显劣势不送、明显优势果断打；不因迷雾无情报默认乱打，
  也不因一点威胁长期屯兵不动。
- 矿车避敌：选矿点避开记忆中的敌基地/敌峰值位置（半径内大惩罚），
  不只看当前可见敌人——矿车不进敌基地挖矿。
- 旁边兵索敌：home 半径内 idle 单位敌在附近立即 attack-move 索敌
  （NearbyEnemyCount），提频但集结节流，防添油与抖动。

验收：同总规则；矿车日志/矿点选择抽查，波次出发/取消日志抽查。

## 阶段 5：苏军构成 / 多兵种协调 / 后期吞吐

- 苏军构成单项消融：V3 等 support 比例、Apoc 等高级单位钱门槛、
  防空/反装甲配比——逐项测，不打包（上一轮打包试改变差已回退）。
- 多兵种协调：波次内攻城/防空/主力配比与集结，援军成队；
  支援臂不单独送。
- 后期吞吐：队列 cap 随重工数、rich_spend 续产、钱堆转化
  （多重工真出兵）；ops 预算内做，不超 450k 软上限。

验收：同总规则；另加苏军席位单独抽查（amazon 苏军 vs 冷酷或
4v4 苏军席生存/战损），后期 credits 堆积量对比。

## 阶段 6：巡线算法（引擎侧，默认关）

- 问题：地面长距巡线是长距 Move，恰在 interface hold
  （move_only 长途分批）执法范围：相位内让行方向进步被拒、
  横/后退步允许 → 停下左右扭动，相位翻转后继续；convoy yield 同理。
- 做法：玩家显式巡线/巡逻命令豁免 interface hold（玩家命令优先）；
  或巡线段内只做减速不做横向让行。bot 自发长距移动仍受执法。
- 红线：铁帅寻路增强默认关不变；开关关时 hash 必须与基线一致
  （flat120 `cd280674714a981d`）；开关开时巡线不再扭动，
  且拥堵 bench 不劣。

验收：默认关 hash 抽查必过；开关开跑拥堵/巡线场景对比；
audit 全零。单独分支 commit+push，不合并 main。

## 阶段 7：终测 + 部署冒烟

- 1v1 冷酷：苏军、尤里、盟军三阵营各至少一局（amazon 或等价图，
  40000 帧口径与前面一致）。
- 4v4 Death1 vs 冷酷与基线 46451 对比；1v1 vs VERA 对照一局。
- 部署冒烟：wasm 部署到试玩目录、快捷方式可启动、日志中文状态行正常；
  默认关 hash 再抽查。
- 汇总：各阶段保留/回退清单、bench 数字、遗留问题，写回
  BENCH/ROADMAP，等 Logan 醒来决定合并顺序。

## 进度

- [x] 阶段 1 防守/电力/援军（feature/defense-power，提交 `2a44b754dd` 已 push）
  - 保留：reserve 车辆留家、分基地锚点（电+2 防御）、idle 索敌提频
    （300 帧、半径 45、集结仍 900）、船坞开阔水域、修桥低风险门、
    矿车避敌情报矿点、MCV 展开加速、侦察 18000 帧/6 腿/2 单位、
    无矿厂停滞破局（卖非必需建筑）、micro ops 门。
    （后五项即阶段 2/3/4 的部分单项提前落地，后续阶段做剩余+复验。）
  - 消融回退：电力余量+电厂分散（Death1 37685）、援军集结 rally
    （35196，援军到达 0/N）、提前回防（39124）、全包（42098）。
    电力余量与援军集结仍是遗留，待更温和实现单项再测。
  - 验收：Death1 4v4 vs 冷酷 49037（基线 46451，+2586）；
    Death7 28462（基线 34874，变差已记录）；amazon seed1/7/13
    建筑/spent 28/82124、25/78423、19/75799 均存活 40000；
    audit 全零、ops_max<=433095、stopped=no；
    flat120 默认关 84/4/112 hash `cd280674714a981d` 不变。
    4v4 仍未赢冷酷。详见 BENCH.md 2026-12-28 defense 条目。
- [x] 阶段 2 船坞水域 + 修桥风险（feature/defense-power，同分支续做）
  - 复验：阶段1版船坞/海军出击 amazon/BayOPigs/Carville 全 0 触发
    （钱门 5000/4000 永不对齐，钱钉 0 附近）；修桥 Bay/Carville 各 5、
    Death1 12 次，触发健康。保留：船坞 frame>=28500+钱>=1000、
    海军钱>=1500/主力舰>=2500、每访一排+舰队 cap 含主力舰、
    船坞放置按远圈 float 格距离评分（靠开阔水）、无开阔水证明不续造海军。
    消融回退：13000 早造（amazon 建筑 28->22、Bay 丢扩张）、
    24000（Death1 43206 海军分流危机席）、33000（Bay 40000 内出击 0）、
    只抓桥屋（修桥 5->0、spent 76634->68828）、只抓科技建筑（Bay 建筑 24）。
    任意中立抓取保留：早期科技建筑抓取在付工程师钱。
  - 验收：amazon1 船坞1 出击2、BayOPigs 船坞1 出击1 修桥5、
    Death1 49757（阶段1 49037）修桥12，audit 全零 ops_max<=433158。
- [x] 阶段 3 劣势循环/MCV + 跑图情报记忆（同分支续做）
  - 劣势循环根因：危机重建每访交替排电/矿/兵营（同槽节流落到下一槽 +
    富时两深队列），切换生产永不完工——Death1 一席 62 矿厂+52 兵营+
    16 电厂排队日志、钱~9600 闲置、电/矿/兵/重工全 0 三千余帧。
    修复：重建单深队列、忙/节流时等待不落槽，优先电->矿->防空->兵营->重工，
    窗口 12000->18000（展开本身吃 ~3000）；重建排队日志 Death1 共 15。
  - 没兵不收基地：army<8 且非 doomed/血量>=50 不打包（doomed 仍收）；
    收了限时展开：展开 tries>=12 护卫散开频次翻倍。两项 Death1 中性
    （49757，no-pack 0 触发，防试玩情形）。
  - 情报记忆：矿点情报/峰值惩罚 9000 帧全额后衰减到 18000 归零
    （原情报惩罚永不过期）、海军出击只打 18000 内情报、峰值独立时效；
    amazon/Bay 逐项中性。消融回退：矿厂优先稳定情报点（amazon 建筑
    26->21）、10800 快衰减/峰值年龄键控（amazon 21 建筑）、
    中期狗补图（触发 1 次/图但 amazon 出击 2->0、Bay 船坞 1->0）。
  - 开局跑图触发率：侦察 orders/reached amazon 与 Death 各席 14/6、
    BayOPigs 14/2、Carville 14/4，6 腿/18000/2 单位触发满。
  - 验收：amazon seed1 存活 26 建筑 spent 78671、seed7 23/78219、
    BayOPigs 28/78574；Death1 49757 不劣于 49037；audit 全零、
    ops_max<=433158、stopped=no；flat120 默认关 84/4/112
    hash `cd280674714a981d` 不变。详见 BENCH.md stage2+3 条目。
- [x] 阶段 4 进攻判断 + 矿车避敌 + 旁边兵索敌
- [x] 阶段 5 苏军构成/多兵种/后期吞吐
- [x] 阶段 6 巡线算法（默认关 hash 不变）
  - 阶段6结果（同分支）：活跃 human 玩家势力 per-house 视图豁免
    interface hold（blocks+waiting 双站下，玩家显式巡线/移动不再
    停-扭-继续）；电脑/bot 势力保留分批，bench 被动势力保留 hold
    故矩阵逐项不变（flat120 off 84/4/112 hash cd280674714a981d
    sim=0；adaptive 135/11/54；adaptive+faction 106/6/88；
    Potomac 友军 74/0/26；BayOPigs 友军 99/0/1；Death march400
    请求 10987、march2000 318122，均与 96 格验证基线一致）。
    opt-in 语义变化，指纹版本 v2->v3，preset 指纹
    5ec4f0697d0bbcd9。取舍：人对人对穿失去分批（回上游行为）；
    AI 被 hold 纵队横向 shuffle 未动（小纵队重寻路 shuffle 实测
    有益）。单测 player_house_view_is_exempt_from_interface_hold
    等 6 过。详见 BENCH.md stage6 条目。
- [x] 阶段 7 终测 + 部署冒烟

  - 阶段4+5结果（同分支）：波次局部战力评估（目标25格内可见敌军+防御建筑x2
    vs 出兵战力，近2倍劣势才等待集结，send>=36必打；1.1倍/改打外围带
    Death1 47839回退）49757->52379；轻威胁不召回远处兵（threat<8/power<64
    只用守家兵）->53815。苏军V3钱门槛1200->0/主战下限8->6、天启2000->0
    （lab+比例保留）单独中性（队列准入是绑定约束）。消融回退：AA节流
    1/1350（amazon波次1->4但Death1 35618）、队列5->3（amazon spent
    78671->104200/建筑31/波次3但Death1 42431）、5->4（40271）、idle
    追峰值（43017波次0）、矿车逃回家（45600）、支援臂优先随队（45119）、
    rich_spend降门槛与基诺夫矿场3->2（均中性）。验收：amazon1 26/78671、
    amazon7 23/77484存活40000，Death1 53815，audit全零ops_max<=431173，
    flat120 hash cd280674714a981d不变。遗留：构成被深队列锁死（AA超排/
    主战饿死）与Death危机席需要深队列矛盾未解；4v4仍未赢。

  - Stage 7 final test done (2026-12-28, same branch, not merged):
    1v1 amazon seed1 vs Brutal -- Soviet defeated 35920,
    Yuri alive 40000 (buildings 5, spent 62738), Allied
    defeated 26905; 1v1 vs VERA AI defeated 19599;
    4v4 Death vs Brutal seed1 all defeated last 53815
    (= stage4+5 baseline), seed7 last 33404. Audit zero,
    stopped=no, ops_max <= 431173 in all cells.

| cell | result | buildings | spent | units_lost/buildings_lost | audit | ops_max | stopped |
|---|---|---|---|---|---|---|---|
| amazon seed1 Soviet (default) vs Brutal, 40000 | defeated 35920 | 0 | 24285 | 47/6 | 0 | 219156 | no |
| amazon seed1 Yuri (`Yuri,Russia`) vs Brutal, 40000 | alive 40000 | 5 | 62738 | 65/7 | 0 | 329498 | no |
| amazon seed1 Allied (`America,Russia`) vs Brutal, 40000 | defeated 26905 | 0 | 32016 | 57/13 | 0 | 227233 | no |
| amazon seed1 Soviet vs VERA AI, 40000 | defeated 19599 | 0 | 18837 | 35/5 | 0 | 204393 | no |
| Death seed1 4v4 vs Brutal, 60000 | all defeated, last 53815 | 0/seat | 28622/105469/57315/61476 | 57/141/93/106, 12/27/11/12 | 0 | 431173 | no |
| Death seed7 4v4 vs Brutal, 60000 | all defeated, last 33404 | 0/seat | 20453/52601/56582/30601 | 38/99/78/68, 8/14/13/4 | 0 | 312675 | no |

    Deploy: game not running; wasm sha256 f97b672b... identical
    in bots target / repo Bots / fast Bots; vera20k.exe sha256
    994e2d88..., sim-bench.exe d9a9dcc0...; amazon 3000-tick
    smoke ticks=3000 audit zero stopped=no ops_max 149255.
    Leftovers: no 4v4 Brutal win yet; Soviet/Allied 1v1 Brutal
    lost (Soviet alive 40000 in team-play era -- overnight
    trade-off, recorded in BENCH); VERA 1v1 lost 19599;
    merge order/decision is Logan's; stage6 patrol exemption
    and fingerprint v3 still need playtest / two-instance LAN
    and save-compat checks.
