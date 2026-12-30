# IronMarshal 全面修复与提升方案（2026-12-29）

依据：`SIMPLE_SUGGEST.md`（Tabbit 调研蒸馏）+ `Analysis.pdf`（原始
审查轨迹）。原则：单变量消融、计数器先行、变差回退记 BENCH、
不重复已否方案（POSTLAB_COMP_ON、WAVE_GATE_ON、depot-before-lab、
强制打包、集结 staging 等）。

当前基线（third-site 合并后 main）：1v1 冷酷苏存活 b23/68850、
盟 limbo b0/62564、尤存活 b6/76694；amazon 普通 b24/29/24；
4v4 Death seed1 全灭 50740、seed7 36974；audit 全零；
flat120 默认关 hash `cd280674714a981d`。

## 阶段一（本轮，feature/comprehensive-plan）：解硬断点

最高杠杆、改动最小、先于一切调参：

1. **A1 pick_vehicle 短路**（decision.rs:465）：`own_main < 12`
   无条件 return Main 使 Support/Advanced 在主战 <12 时不可达，
   盟军主战峰值 10 → 光棱/幻影全程 0。改为 AA 上限压到地板 2
   后 fallthrough 到 support/advanced 比例（自带主战下限）。
   计数器 VEH2_QUEUED / SUPPORT_QUEUED / VEH2_BLOCK_MAINCORE
   进状态行。证实标准：盟军 veh2q/supq > 0 且 blockcore > 0。
2. **B1 防御塔前置漏雷达**：prereqs_of SLOT_DEFENSE 苏/盟补
   SLOT_RADAR（尤里待 INI 核实），RULES.md 同步。修 A4 第三
   站点重建序无雷达强排光棱塔异步拒绝死锁的一半。
3. 注释脱节修正（Allied adv gate 700→0）。

验收：三阵营 1v1 冷酷、4v4 Death1/7、amazon 普通三种子、
audit 零、ops 帽、flat120 默认关 hash 不变。

## 阶段二：MCV/depot 死链与重建前置全覆盖

- A4 另一半：rebuild 循环统一 prereqs_met 校验 + missing_prereq
  跳过/重定向，REBUILD_PREREQ_SKIPS 计数；B5 building_queue_allowed
  与 RULES_REDIRECT 顺序、nslot/surplus 路径查表覆盖。
- A2 mcv_pending 真实工厂校验（Factory_Vehicle_Type）、入队失败
  解冻+允许重试，MCV_QUEUE_CONFIRMED/FAILED/COMPLETED 计数；
  取消爆发与 MCV 入队分帧。
- A3 depot_insurance_wanted 实验室站立后放宽（labs>=1 &&
  money>=400），DEPOT_INSURANCE_BUILT 计数。保持 depot 在 lab 后。
- A5：LAB_QUEUE_FRAME 正常序更新+工厂类型校验；expansion_saving
  queue_cap=1+1800 帧超时；僵尸工程师后期偷占分支。

## 阶段三：敌情记忆表（4v4 最大杠杆，H1）

Visible 自限固定容量 24 槽敌建筑/防线记忆（5400 帧有效）：
波次目标失视兜底 + wave_local_verdict 记忆防线战力。
计数 MEM_BLDG_RECORDED / MEM_TARGET_USED / MEM_TARGET_CLEARED /
MEM_LOCAL_HOLD。5 种子 A/B，平均存活 +15% 且计数触发才保留。

执行记录（2026-12-29，feature/stage3-intel）：先触发审计
（六条门挡计数，见 BENCH）再记忆表。记忆零额外扫描记录、
波次兜底+危机目的地避敌惩罚真实被读（MEM_USED 12/17）；
Death1 55516 基线相同、Death7 40391->47471，盟军 limbo->
38501 败回归。+15% 平均存活未达成，记忆保留因计数触发+
Death7 改善，盟军功能存活仍开放。

## 阶段四：规则表核实与计数器补齐

- B2 尤里 YGAT/DISC 无效类型名：查游戏 INI 真实名与前置
  （DISK 工厂/前置），修 state.rs + prereqs_of + RULES.md。
- B3 苏军 V3 support 前置表（radar 非 lab）；B4 船坞前置核 INI。
- D 计数器：rule_redir 状态行、QUEUE_REFUSED 分槽、WAVE_BLOCK_*/
  WAVE_HELD/RETARGET、playbook 汇总行、crisis nopack/cooldown、
  SHIPYARD_WATER_REJECTS / NAVAL_QUEUED / SW_BUILDING_QUEUED。

## 阶段五：遗留专项（按试玩反馈排序）

海军用法、美国大兵/重装部署探针、导弹车贴脸距离、成团集结
（非 staging 版）、集合点避桥/矿/门口、侦察记忆推断深化、
渲染叠加层视觉确认、红警 2027 质感渲染（最后）。

## 红线

确定性核心、兼容指纹、寻路默认关、Visible+audit 公平、素材
不进仓、PR base=li589/IronMarshal main、游戏在跑不覆盖部署。

## 阶段二执行记录（2026-12-29，feature/stage2-mcv）
A2-A5 已落地；LAB stamp 团队席有害改单席门控，expansion
超时消融有害保持关。验收全格与阶段一基线逐项相同，
audit 零，flat120 hash 不变。详见 BENCH phase 2。

## 工程师可用性链执行记录（2026-12-29，feature/engineer-chain）
stage3 门挡定位后专项：补位优先排队是单项收益来源，盟军
1v1 冷酷存活（b1）；低门槛 11670、任务预留 25555、团队席
全开 Death1 40865 均已否。保留单席盟军限定版（常备2+
补位优先+冷却1500）。遗留：团队席工程师可用性、尤里
工程师门槛永不对齐（queued0）、盟军功能基地。详见 BENCH。

## Stage 4 execution record (2026-12-29, feature/stage4-rules)
B2 done wider than planned: probe found TANYA/DISC/BOOMER/MAGNET
dead, fixed TANY/DISK/BSUB/TELE; Yuri anti_air empty. B3 V3
radar prereq in table. B4 shipyard INI edge unverified (queue
gate masks it). D counters landed as s4 status line; rule_redir
and shiprej zero in all cells incl BayOPigs, trigger proof open.
Allied brutal b2, Death1 51742, rest baseline-identical.

## Team-seat engineer execution record (2026-12-29, feature/team-engineer)
Team queue count was not the constraint (5-6/seat, task_b 9-15,
bridge_no_eng 37-52): dispatch deaths drain replacements.
Cap total queued at 3/team seat retained (Death1 56317, Death7
47471 identical); cap2 and dispatch discipline ops-stopped a
seat (red), want2 29884, priority 41071 rejected. Solo cells
baseline-identical. Engineer survival in team seats remains
open; stage 5 next.

## Stage 5 execution record (2026-12-29, feature/stage5-navy)
Navy/unit deployment only; rendering last. Shipyard money
gate dropped (gate audit: money<1000 blocked BayOPigs 339 /
Pacific 119 after frame 28500), capital ships join sorties +
hurt-ship retreat + wave-target fallback (counters 0 in bench,
capital never stands -- unverified), support standoff retained
(amz13 b24->26, Pacific b22->23). GI deploy ablated harmful
both versions (Allied defeated 32470 / limbo b0, deployed peak
0-2 despite orders) -- switch off, code kept. BayOPigs b29,
Death1 56317 / Death7 47471 baseline-identical, 4v4 still
not won. Detail BENCH stage 5.

## 4v4 Brutal push execution record (2026-12-29, feature/4v4-brutal)
Baselines Death1 56317 / Death7 47471 / PowdrKeg 28174 /
Roulette 49596. Six team-seat ablations (SW early, depot
early, expand early, hard params, aid big, wave hold) all
harmful or inert on Death1/7 -- see BENCH. No mechanism
retained, switches OFF. Next lever is economy throughput
(refinery/harvester survival under rush), not tempo gates.

## Rush economy execution record (2026-12-29, feature/rush-economy)
Lean defense retained (Sov brutal b23->b25), harvester caps 4/refinery + 14 total retained, Yuri slave cap and 2/refinery balance ablated harmful, thief/disc counters 0 unverified. Death1 55091 / Death7 47471 / PowdrKeg 28174 / Roulette 3 seats alive at 60000. 4v4 still not won. Detail BENCH rush economy.
