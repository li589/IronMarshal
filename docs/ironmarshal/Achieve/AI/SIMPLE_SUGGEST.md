一句话结论：4v4 赢冷酷的最大杠杆是在 Visible 自限下补全「敌方建筑与防线记忆表」并接入进攻选靶与局部兵力比（wave_local_verdict），消除失视后波次盲奔出生点与对迷雾防线读 0 硬撞的战损黑洞；而解开当前 1v1 盟军“实验室后光棱/幻影 0”最直接的硬断点，是 decision.rs:465 对主战存量 < 12 的提前短路返回。

A. 决策死亡（按优先级）
A1. 盟军实验室→光棱/幻影死链：pick_vehicle 在 own_main < 12 时直接短路，永久跳过 Advanced/Support

文件:行号：bots/ironmarshal-bot/src/decision.rs:465-467、bots/ironmarshal-bot/src/economy.rs:2361-2372,2447-2449、bots/ironmarshal-bot/src/state.rs:78
证据：

state.rs:78 将 POSTLAB_COMP_ON 设为 false，economy.rs:2361 插队通道关闭。
在 economy.rs:2200-2207,2447 中，veh 仅统计 VEHICLE（灰熊 MTNK），VEHICLE2（光棱 SREF）与 SUPPORT（幻影 MGTK）分别计入 veh2 与 support。
当有雷达后，economy.rs:1954-1955 使 eff_air >= 1，decision.rs:377 使 want_aa >= 2。一旦车厂先出满 2 辆 FV（own_anti_air >= 2），只要 own_main < 12 且 enemy_air < 6，decision.rs:465-467 便直接 return VehiclePick::Main，导致第 479–494 行的 Support（幻影）和第 511–516 行的 Advanced（光棱）在灰熊凑够 12 辆前不可达。
实测中盟军主战峰值仅 10（strategy.rs:383-384、BENCH.md:2660），且 queue_cap 为 5（decision.rs:160）每访最多连排 8 个，队列被 MTNK 占满；另外 decision.rs:499 注释写 Allied gate is 700 而第 504 行实际写的是 0，代码与注释已脱节。


影响：盟军在 relocation-timing 轮站起 GATECH 后，SREF/MGTK 依然全程 0，只能用灰熊与冷酷犀牛/天启换血，第三站点必崩。
建议改法：在 decision.rs:465 不再对 own_main < 12 无条件 return VehiclePick::Main——仅将它用于拦截超额 AA（当 own_anti_air >= 2 && enemy_air < 6 时跳过 AntiAir 队列，继续向下走 Support/Advanced 比例判断，靠 own_main >= 6 和 own_advanced * 3 < own_main.max(4) 控制比例）；同时在 economy.rs 与 state.rs 新增 VEH2_BLOCK_MAINCORE、VEH2_QUEUED、SUPPORT_QUEUED 计数器并打印到状态行。（注意：不启用被 BENCH.md 注记抢矿车且在低 core 未触发的 POSTLAB_COMP_ON。）
预期 bench 变化：1v1 冷酷盟军 GATECH 站立后 veh2/support 从 0/0 变为 >= 2/2，改善中期对抗犀牛/步兵海的交换比；amazon 普通盟军出击火力提升、4v4 盟军席位输出上升。

A2. depot -> 替代 MCV 死链 1：mcv_pending 凭时间戳盲锁全军生产，且同帧“先取消后入队”存在异步时序与一次性锁死

文件:行号：bots/ironmarshal-bot/src/economy.rs:1978-2000,2215-2356、src/sim/ext_modules/orders.rs:6-9,628-636、src/sim/production/factory.rs:1821-1834
证据：

economy.rs:1978-1983 的 mcv_pending 仅检查 (ZOMBIE_MCV_QUEUED > 0 && YARD == 0) || INSURANCE_MCV_QUEUED > 0 且 frame - EXPAND_QUEUED_FRAME < 2700，完全不查 Prop::Factory_Vehicle_Type 或队列中是否真有 MCV。
economy.rs:2285-2301 爆发式发送 50 条 CancelProductionByType（all=false）后同帧在第 2420 行立刻发送 queue_production(MCV)。但宿主 orders.rs:6-9 把模块命令推迟到下一帧执行；且 factory.rs:1821-1834 在 all=false 时每次优先删队列末尾而非立刻清掉 active head。若第 2420 行的 MCV 入队因 MaximumQueuedObjects 或取消未清完被异步拒绝（QueueFull），或重工在建造中途被摧毁，mcv_pending 依然冻结全军兵营/重工 2700 帧！
economy.rs:2263 要求 INSURANCE_MCV_QUEUED == 0，整局只能排一次；一旦失败或中途重工被炸，永不再排。同时 economy.rs:1991 每 450 帧强制让全部在图部队 guard(war)，在 insurance_mcv 期间把本可用于拦截敌军的部队全钉死在重工旁。


影响：替代/保险 MCV 没出厂先自废全部兵力生产与外围机动，成为 mcv-complete 轮战损仍输窗口的直接原因。
建议改法：

为 mcv_pending 增加真实工厂校验：当 frame - EXPAND_QUEUED_FRAME >= 60 且 Prop::Factory_Vehicle_Type != ty(MCV).0 时，判定入队失败或已被取消，立即解除 mcv_pending 冻结并累加 MCV_QUEUE_FAILED 计数（允许在冷却后重置 INSURANCE_MCV_QUEUED 试探）；仅在真正在产 MCV 时才限制新队列，且取消爆发改在前一帧或仅当 vqueued > 0 时与 MCV 分帧触发。
增加 MCV_QUEUE_CONFIRMED、MCV_COMPLETED、MCV_QUEUE_FAILED 计数器，并将 MCV_QUEUE_CANCELS/INSURANCE_MCV_QUEUED/MCV_GUARDS 打入周期状态行。


预期 bench 变化：消除“MCV 入队失败却白白停产 2700 帧”的假死窗口，提高 MCV_COMPLETED 实产率。

A3. depot -> 替代 MCV 死链 2：depot_insurance_wanted 钱门与重建窗口错位，导致第一次转移后无法提前站稳维修厂

文件:行号：bots/ironmarshal-bot/src/decision.rs:1395-1418、bots/ironmarshal-bot/src/economy.rs:235-248,494-517
证据：

正常 build() 路径 economy.rs:494-517 依赖 decision::depot_insurance_wanted，其门槛为 frame >= 18000 && money >= 1000 && army >= 10 && !defending（decision.rs:1414-1417）。在 1v1 冷酷与 4v4 劣势局，资金长期被生产队列扣至 < 500 或处于 Defend，18000 帧后该保险几乎不触发。
因此盟军只能拖到第 2 次转移后的 crisis rebuild 窗口（economy.rs:235-248，门控为 LAB >= 1 && DEPOT == 0 && Factory_Building_Queued == 0），此时已是第 25801 帧（BENCH.md:2777），距离建造场与重工被推平只剩不到 2000 帧，不够建完维修厂再造 3000 块的基地车。（注：BENCH.md:2750 已否“把 depot 排在 lab 之前”和 DEPOT_PREEMPT_ON，不可重蹈。）


影响：替代 MCV 永远卡在“需要至少 2000+ 帧的完整建造链，但新站点只能撑 ~1500 帧”。
建议改法：在保持 depot 仍在 lab 之后（不违背已否消融）的前提下，放宽正常期 depot_insurance_wanted（decision.rs:1414-1415）：一旦 labs >= 1（意味着实验室已站立、已进入后期），将 frame >= 18000 与 money >= 1000 放宽为 labs >= 1 && money >= 400（Factory_Building_Queued == 0 时直接排，像其他建筑一样按建造步扣款，无需攒满 1000 现金），并增加 DEPOT_INSURANCE_BUILT 成功计数。
预期 bench 变化：1v1 盟军在首次/早期站起实验室后提前 3000–5000 帧站稳维修厂，为第 2/3 站点争取足够 MCV 生产窗口。

A4. 盟军第三站点重建死链：RELOCATIONS >= 3 的 rebuild 列表在无雷达时先排 DEFENSE，被异步拒绝卡死整个重建循环

文件:行号：bots/ironmarshal-bot/src/economy.rs:153-168,249-298
证据：

当 allied && ALLY_SEEN_MAX == 0 && RELOCATIONS >= 3 时，economy.rs:158-168 定义的重建序为 POWER(2) -> BARRACKS(1) -> DEFENSE(2) -> WAR_FACTORY(1) -> REFINERY(2) -> AA_DEFENSE(2) -> RADAR(1) -> LAB(1) -> DEPOT(1)。
顺着 economy.rs:249-298 循环执行时，RADAR 排在第 7 位，而第 3 位的 DEFENSE（盟军光棱塔 ATESLA）前置要求 RADAR！第 263 行仅写了 if slot == AA_DEFENSE && count_standing(RADAR) == 0 { continue; }，没有跳过无雷达时的 DEFENSE！
同时，虽然开启了 RULES_REDIRECT_ON，但 decision.rs:1319 错误地把 SLOT_DEFENSE 的前置只写成了 &[SLOT_BARRACKS]（见 B1），所以 missing_prereq(DEFENSE) 返回 None，不会重定向去排雷达！第 285 行直接发出 queue_production(ATESLA)，被引擎异步拒绝，紧接着第 266 行把 REBUILD_SLOT 锁在 DEFENSE 上原地干等 900 帧然后 break，直接堵死后面的 WAR_FACTORY、REFINERY 与 RADAR！
BENCH.md:2871 实证记录完美印证了这一 bug："third-site: functional base at 30000 (army16, money2990, war0)"——第 3 站点空有 2990 块却连重工（war0）都建不出来！


影响：直接导致 1v1 盟军第三站点“有钱无重工无防御塔”，2990 块闲置到死，是“第三站点守不住”的头号代码死结。
建议改法：

在 decision.rs:1319 修正 SLOT_DEFENSE 前置包含 SLOT_RADAR（见 B1）。
在 economy.rs:263 增加前置校验（对 rebuild 循环中任何 !decision::prereqs_met(slot, ld(&SIDE), &standing) 的条目调用 missing_prereq 或 continue 跳过，禁止无雷达强排 DEFENSE），或把 RADAR 移到 DEFENSE 之前、先把 WAR_FACTORY 建出。增加 REBUILD_PREREQ_SKIPS 计数。


预期 bench 变化：1v1 盟军第三站点 war0 与 2990 闲钱问题消失，重工与后续雷达按时落地。

A5. 实验室延迟打包状态失步 + 僵尸工程师后期无目标 + expansion_saving 攒钱死锁

文件:行号：bots/ironmarshal-bot/src/crisis.rs:665-685、bots/ironmarshal-bot/src/economy.rs:93-99,628-649,2030-2036、bots/ironmarshal-bot/src/opening.rs:460-497
证据：

crisis.rs:665-672 判断实验室在建仅靠 frame - LAB_QUEUE_FRAME < 3600，而 LAB_QUEUE_FRAME 只在 economy.rs:288（crisis rebuild）更新，在正常序 economy.rs:672,716 不更新；且若期间 LAB 被取消或顶替，仍会误延打包。
economy.rs:2131 僵尸状态下免门槛出的工程师，到了 opening.rs:460 被 OPEN_CLOSE == 1 && frame < 15000 && army >= 14 锁死，后期无处偷家。
economy.rs:2030-2036 在 saving 模式下 queue_cap = 2 + (WAR_FACTORY - 1).clamp(0,3)*2（双重工时仍允许队列深度 4），车厂持续吃光收入导致永远攒不到 EXPAND_MONEY(2000)，同时 economy.rs:628 又因 saving == true 锁死了第 3 矿与 LAB。


建议改法：crisis.rs:667 校验 Factory_Building_Type == ty(LAB).0；economy.rs:2030 在 saving 为真时固定 queue_cap = 1 并加 1800 帧攒钱超时回退；opening.rs 或 economy.rs 为僵尸在图工程师增加 15000 帧后无视野限制外任何可见敌关键建筑的偷占分支，配 PACK_DELAY_VALID、EXPAND_SAVING_TIMEOUT、ZOMBIE_ENG_CAPTURED 计数。
预期 bench 变化：减少误延迟打包和双矿期“卡 3 矿+卡高科+卡扩张”的僵局。


B. 规则漏洞（RULES.md vs decision.rs::prereqs_of 与排队盲区）

优先级位置证据与不一致点影响建议改法与计数器B1（高）​decision.rs:1319 vs RULES.md:21 vs economy.rs:110-113,341代码与文档均写 DEFENSE => &[BARRACKS]，漏写 RADAR。economy.rs:110 注释自证苏/盟主防御塔（光棱塔/磁暴线圈）需要 RADAR 才能通过引擎 buildable_by_player如 A4 所述，missing_prereq(DEFENSE) 漏检 RADAR，在 RELOCATIONS >= 3 重建序和切列表时反复触发异步拒绝与 900 帧看门狗死锁同步修正 RULES.md 与 decision.rs:1319（苏/盟 &[SLOT_BARRACKS, SLOT_RADAR]，尤里按 rulesmd 核实后同步），加 REBUILD_PREREQ_SKIPS 计数B2（高）​state.rs:621,623、decision.rs:1325,1327-1335、RULES.md:37尤里 anti_air: "YGAT" 和 aircraft: "DISC" 均为无效类型名（BENCH.md:2601-2602 已注记未解决）；RULES.md 与 prereqs_of 对尤里空军写了 [RADAR, LAB]，但原版 YR 中 DISK 实名为 DISK 且由重工/高科而非机场建造ty(AIRCRAFT) 在尤里方为 None，尤里全程零空军；且若将来修正为 DISK，prereqs_of 写错会导致 RULES_REDIRECT 误导建雷达只读核实游戏 INI 中 DISK 的真实 Prerequisite= 与 Factory=，修正 state.rs:623 与 prereqs_of(SLOT_AIRCRAFT, 2) 及 RULES.mdB3（中）​decision.rs:1326 vs economy.rs:2411 vs RULES.md:36prereqs_of(SLOT_SUPPORT, 0) 写 &[SLOT_WAR_FACTORY, SLOT_LAB]，但 economy.rs:2411 实际按苏军只需 radar 即可出 V3表与代码语义分裂，若未来 train() 统一接入 prereqs_met 会误锁苏军 V3在 decision.rs:1326 区分 if side == 0 { &[SLOT_WAR_FACTORY, SLOT_RADAR] } else { &[SLOT_WAR_FACTORY, SLOT_LAB] }，同步更新 RULES.mdB4（中）​decision.rs:1316 vs RULES.md:23SLOT_SHIPYARD => &[SLOT_REFINERY]；而在原版 YR 中船坞前置为 POWER（或仅电厂，无需矿场）。另 RULES.md:19 写 war_factory 前置为 矿场，均与 decision.rs:1316 一致若失矿场但有电厂，查表会误把船坞判为不可达并重定向去建矿场（在无矿破产局可能错序）核对 rulesmd.ini 船坞 Prerequisite= 后保持两处一致B5（中）​economy.rs:93-99,104-129,235-298,320-354,408,451,483,509,567,588,613,2083-2559大量排队路径未走 missing_prereq / prereqs_met 查表：包括 crisis rebuild（economy.rs:249-298）、跳过电/防后的 nslot 回退（economy.rs:588,613）、surplus_build（economy.rs:567）、以及全部 train()（除 SUPPORT 外）。且 economy.rs:642 的 building_queue_allowed 在 RULES_REDIRECT_ON（line 662）之前直接 return：非必要建筑被拦时，即使它缺的前置是必要建筑（如重工/矿场），也走不到重定向nslot 回退若刚好选中缺前置的 LAB/DEFENSE，直接打到 OrderRefused；building_queue_allowed 提前返回会吞掉前置重定向机会将 missing_prereq 校验抽成统一 helper 覆盖 rebuild 与 nslot 路径；将 RULES_REDIRECT_ON 移到 building_queue_allowed 之前，对重定向出的 missing 再过一次 building_queue_allowed 判定；补充 RULE_REDIRECTS 状态行打印及 RULE_REDIRECT_REFUSED 计数

C. 战略盲区与 4v4 最大杠杆
候选对比判断

进攻集结：BENCH.md:2158,2197 已实证 300 帧重整和 staging 会打断行军并输掉战斗，当前单一 attack-move 抱团已是强基线。
多线调度：4v4 前期被经济与多路压制，很少达到 len >= 30（strategy.rs:1072），硬拆多线只会加速被逐个吃掉。
局部兵力比判断：strategy.rs:960-1046 已有 wave_local_verdict，但之所以频繁失灵（waves dive into the base interior and get surrounded），根源是没有对迷雾中已探测过的敌建筑/防线做记忆，导致 enemy_local == 0 盲冲。
危机转移目的地质量：crisis.rs:6-230 已包含盟友聚类锚点、矿密度和 Placeable 验证，4v4 并非卡在选址单一参数上。

最大杠杆：侦察记忆推断与持久化敌情表（Pure-Visible Memory & Threat Inference）​


代码行证据：

strategy.rs:720-725：INTEL_CELL 仅保存单点坐标，且会被移动中的敌方矿车（line 582-586）反复覆盖漂移，甚至整局无刷新（BENCH.md:2424 记录 INTEL_FRAME never set）。
strategy.rs:704-707：ENEMY_PEAK_CELL 只在敌军进入基地 30 格（distance2 <= 900, line 651）时更新，中场侦察到的敌军集结/防线毫无记忆。
strategy.rs:945-954 & 1192-1253：attack_wave 只看瞬时 Visible == 1 的敌建筑；一旦侦察单位死亡或视野短暂丢失，已发现的敌矿/重工立刻“失忆”，全军退化为 scout_target（tactics.rs:1037-1069）按 0..7 出生点瞎转。
strategy.rs:972-1020：wave_local_verdict 对 target 半径 25 格只数瞬时可见单位，目标在迷雾里时 enemy_local == 0 直接放行撞防线。
对照组：src/sim/vera_commander/army/formation.rs:540-573 与 src/rules/vera_ai.ini:82-93 靠纯己方视野维护 MemoryFrames=5400 记忆表与 EnemySpendPercent 未见兵力估算，避免了“失视就当敌人不存在”的盲区。



可证伪假设（H1）​：
在严格遵守 Visible 自限（不透雾、不读全图、audit 全零）的前提下，为 IronMarshal Bot 增加一个「基于己方可见记录的固定容量敌方建筑/防御记忆表（有效期 5400 帧）」，用于 ① visible_enemy_building 为 None 时的波次目标兜底（接近 8 格内无建筑则清槽），和 ② wave_local_verdict 补充计算目标 25 格内记忆防线（防御建筑×2）战力，能够显著减少 4v4 波次盲逛出生点与盲撞重防的送兵损耗，从而拉长 4v4 对冷酷的存活时间与换战比。


最小实验设计：

改什么（仅改 bots/ironmarshal-bot/src/）：

state.rs：增加固定大小静态数组（24 槽位：MEM_CELL[24]、MEM_FRAME[24]、MEM_POWER[24]、MEM_IS_DEF[24]），以及计数器 MEM_BLDG_RECORDED、MEM_TARGET_USED、MEM_TARGET_CLEARED、MEM_LOCAL_HOLD。
strategy.rs::scan_enemy_composition：遍历可见敌方建筑时写入/刷新 24 槽记忆表（按建筑类型估值 unit_power 或固定防御权重，同坐标覆盖）；当己方任意单位处于某记忆建筑 8 格内而本帧扫描未见该建筑时，清除该槽位（已摧毁确认）。
strategy.rs::attack_wave：当 visible_enemy_building 返回 None 时，优先从记忆表中选未过期（<= 5400 帧）且距离/价值最优的建筑坐标，之后才退回 scout_target；在 wave_local_verdict 计算 enemy_local 时，累加目标 25 格内未过期记忆防御塔（×2）战力（不覆盖已有可见单位以防重复计数，可按坐标去重）。


跑什么 bench：

实验组：sim-bench 4v4 Death.mmx（--computers 8 --teams 1,1,1,1,2,2,2,2 --difficulty normal,normal,normal,normal,hard,hard,hard,hard --ticks 60000），5 种子 1, 3, 7, 11, 13 与当前 main 基线逐格 A/B 对比。
回归护栏：1v1 amazon.mmx 冷酷苏/盟/尤（40000 tick）、amazon 普通 1/7/13、flat120 默认关 crossing；确认 audit == 0、ops_max < 450k、final_hash == cd280674714a981d。


证实 / 证伪数字标准：

证实：5 个种子中 >= 4 格触发计数有效（MEM_TARGET_USED > 0 且 MEM_LOCAL_HOLD > 0），4v4 平均最终败北帧/最晚存活帧较同日基线提升 ​>= +15%​（或出现胜局），且 1v1 苏/尤保持存活、普通局无回退、ops_max < 450k、audit == 0。
证伪：若 5 种子平均存活帧持平或下降（如 MEM_LOCAL_HOLD 过度卡死波次导致 hoard_cap 堵兵、单位 spent 下降），或 ops_max 逼近 450k 软帽无收益，即证伪并立即回退。

D. 计数器缺口清单

模块 / 文件:行号现有状况（缺口）导致的问题建议补充的计数器（写入 strategy.rs 3000 帧状态行）economy.rs:674 / state.rs:284（RULE_REDIRECTS）有计数器但未在 strategy.rs:73-364 状态行打印；且无排队成功/被拒计数改了前置表不知道是否真重定向成功或被异步拒状态行补打 rule_redir；新增 RULE_REDIRECT_REFUSEDeconomy.rs:227,242,511,2298,2345,2350 / state.rs:285-290DEPOT_INSURANCE_QUEUED、MCV_QUEUE_CANCELS、INSURANCE_MCV_QUEUED、MCV_GUARDS、FORCED_PACKS 全未进状态行；且全缺“入队确认/产成/复活成功”计数仅知发过下单命令，不知 MCV 是否被 QueueFull 拒掉或是否在重工毁前建成状态行补打上述计数；新增 MCV_QUEUE_CONFIRMED、MCV_QUEUE_FAILED、MCV_COMPLETED、ZOMBIE_RECOVERED、DEPOT_INSURANCE_BUILTstate.rs:1001-1003（QUEUE_REFUSED）所有 cmd==9 拒绝混计为一，且未打印在状态行看不出是建筑、防御塔还是车厂/空军在被异步拒分槽统计 QUEUE_REFUSED_BLDG / DEF / VEH / AIR 并打印strategy.rs:960-1047（波次与局部战力比）wave_local_verdict 的 held/retarget 以及 wave_ready / third_hold 全无计数器，只有散落日志调波次门槛或局部战力比后不知拦截了多少波新增 WAVE_BLOCK_CORE、WAVE_BLOCK_THIRD、WAVE_HELD、WAVE_RETARGETeconomy.rs:576-649（建造门控拦截）building_queue_allowed 与 expansion_saving 拦截、POWER 跳过后 nslot 均无计数不知高科/矿场被哪个门控拦住多少次新增 BLDG_GUARD_SKIPS、EXPAND_SAVING_SKIPS、EXPAND_SAVING_TIMEOUTtactics.rs:426-1446（Playbook 全部打法）harass 无退出分类（超时/阵亡/守军）与拦截门；dual 无汇合/败退分类与拦截门；air_strike 无 AIR_RETURNS 原子计数；AMBUSH/DUAL_EXITS/WEIJIU/HERO/KITE/LURE 未进 strategy.rs 状态行Playbook 0 触发或负收益时只能肉眼 grep 单局日志统一在 strategy.rs 增打 playbook 汇总行；补齐 HARASS_BLOCK_*、HARASS_EXIT_*、DUAL_BLOCK_*、DUAL_CONVERGE/DUAL_RETREAT、AIR_RETURNScrisis.rs:618-685,805 / state.rs:1218,1237 / tactics.rs:68-203危机 no-pack、冷却拒绝、relocate_move 中止、盟友转移落地、micro 脱离/集火均无计数器转移失败与撤退微操效果黑盒化新增 CRISIS_NOPACK、CRISIS_COOLDOWN_BLOCK、RELOC_ABORTED、ALLY_RELOC_DEPLOYED、MICRO_BREAKOFF、MICRO_FOCUSeconomy.rs:358-462,2530-2560（海/超武）无 SHIPYARD_WATER_REJECTS、NAVAL_QUEUED、SW_BUILDING_QUEUED不知船坞/超武门控实际触发次数新增上述三项计数器并打印

下一轮只做一件事
推荐：修复 bots/ironmarshal-bot/src/decision.rs:465（联合 B1 修复 SLOT_DEFENSE 漏 SLOT_RADAR 前置）中 own_main < 12 对实验室高级兵种的短路死锁——具体聚焦「解开 pick_vehicle 在 lab == true 时被 own_main < 12 锁死光棱/幻影的单变量实验」并配套计数器。
理由：

严格符合单变量消融规范：decision.rs:465 的 if own_main < 12 && own_anti_air >= 2 && enemy_air < 6 { return VehiclePick::Main; } 是经过代码行实证的 100% 硬短路，在 allied-lab、lab-survival、relocation-timing 连续多轮已经把 GATECH 建出来的前提下，只要这一行不改，后面任何 1v1 盟军/4v4 盟军席位调优都只能测试“纯灰熊”而测不到光棱/幻影的真实战力。
改动极小、零红线风险：仅调整 decision.rs:465 的返回条件并在 economy.rs / state.rs 加入 VEH2_BLOCK_MAINCORE、VEH2_QUEUED、SUPPORT_QUEUED 计数，不触碰任何确定性核心、兼容指纹、默认关寻路开关，也不重复 BENCH.md 已否的 POSTLAB_COMP_ON / WAVE_GATE_ON。
承上启下：先用这一轮验证盟军站起高科后能否靠光棱/幻影打破 1v1 冷酷 limbo（同时排除它对苏/尤/4v4 的负效应）；紧接着下一轮再将全部预算投入 C 节的「敌方建筑/防线记忆表」最小实验，冲击 4v4 赢冷酷。

后续动作：如需按此方案推进，可先由执行侧开分支做 decision.rs:465 单变量改动（带上述计数器）并跑 1v1 盟/苏/尤 + 4v4 Death 矩阵对比。