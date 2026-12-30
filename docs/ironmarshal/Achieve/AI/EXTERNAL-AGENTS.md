# 外部 Agent 协作模板（DS / Gemini / Kimi / MiniMax 等）

> 用途：Logan 在开发机上用外部模型继续开发 IronMarshal，
> 额度有限，把额度用在提升 AI bot 品质和水平的刀刃上。
> Tabbit GPT 额度太少基本用不了；但额度耗尽时正在跑的任务不会被终止、会跑完——
> 所以更要一次性把大任务交完整，别拆小问答浪费启动。
> 本文件是复制粘贴用的提示词模板 + 红线清单。基线：main（2026-12-28，e5f82716b5）。

## 分工原则（先读）

| 谁 | 干什么 | 为什么 |
|---|---|---|
| 强推理模型（Gemini-4-Hydrogen 超高 / Kimi-K3.1-Pro / Neon / Carbon） | **只读 critic review + 大任务主攻**：审 bot 决策代码 + bench 数字，找决策死亡、规则漏洞、战略盲区；或一次性完整实现一轮 | 一次高质量审查/完整任务胜十次盲调参；上游 AGENTS.md 要求每 PR 独立只读审查，一直没执行 |
| DS-1214 / MiniMax-M4 | **批量消融执行**：参数扫描、多种子矩阵、日志分析，产出数字 | 便宜量大，适合跑量 |
| Tabbit GPT | 基本不用（额度太少）；若用，只交一次性大而完整任务——额度耗尽正在跑的任务不终止会跑完 | 拆小问答必亏 |
| Muse（主） | 确定性核心、兼容指纹、部署、合并决策、bench 口径 | 红线区不外包 |

## 用法铁律（额度刀刃）

1. **一次性大而完整任务**：一个任务交完背景、目标、红线、验收标准、产出格式，
   让它一口气跑完。不要多轮小问答——每轮重读上下文烧额度，且 Tabbit 类
   额度耗尽正在跑的任务不终止会跑完，大任务才吃满这个规则。
2. **增量落盘**：要求它边做边把阶段结果写文件（审查报告/消融数字/日志），
   中途断了也有产出；最终报告引用落盘文件，不要只留聊天里。
3. **验收标准写死在任务里**：bench 矩阵、audit 全零、默认关 hash、计数器要求
   全部预先写明（见下方验收口径），不靠事后追问。
4. **沙箱搜索约束**：外部 agent 沙箱 grep 全仓约 30 秒超时。任务里必须约束
   搜索范围（只搜 `bots/ironmarshal-bot/src/`、`docs/ironmarshal/` 等指定目录）
   并给单次搜索超时；禁止全仓 grep，禁止无范围 find。先读指定文件，
   需要定位符号时在限定目录内搜。

**不要让两个外部 agent 重复已做的消融。** 已否方案都在 `docs/ironmarshal/BENCH.md`，
开工前先读 BENCH 最近 200 行 + `docs/ironmarshal/RULES.md` + `docs/ironmarshal/ROADMAP.md`。

## 当前 bot 状态速览（喂给外部 agent 的上下文）

- 1v1 冷酷 amazon：苏军存活、尤里存活、盟军 limbo 存活（跑满 40000 但终局建筑 0，
  非功能基地）。盟军死链：实验室站起后光棱/幻影仍 0、建造场被推平后替代 MCV
  生产窗口守不住、第三站点展开后守不住。
- 4v4 Death vs 冷酷：seed1/seed7 均全灭（最近 50740 / 36974），**仍未赢**。
  目标：4v4 打赢冷酷、单席对冷酷不落下风（冷酷经济作弊不是借口，真人可 1v4）。
- bot 定位：Wasm 外挂、Visible 自限、玩家经济、audit 全零；不学 VERA 的透雾和
  1.25 倍收入。难度三档 IronMarshal 新手/标准/专家，只调参数不作弊。
- 已知弱项：进攻不成团集结、集合点避桥/矿未做完、海军能造不会用、美国大兵/
  重装部署未探针、导弹车贴脸、开局探图弱、侦察记忆推断不完整、yield 协商
  触发待试玩验证、kind3 窄道意图未用。

---

## 模板一：强模型只读 Critic Review（Gemini-4-Hydrogen 超高 / Kimi-K3.1-Pro / Neon / Carbon，复制整段）

```text
你是 IronMarshal（红警2 VERA20K fork，仓库 D:\temp_desktop\Proj\IronMarshal）的
独立只读审查员。只读：不改任何文件、不提交、不部署。你的产出是一份审查报告。

先读（按顺序）：
1. docs/ironmarshal/RULES.md（前置规则清单，Logan 已确认）
2. docs/ironmarshal/BENCH.md 最近 300 行（已否消融都在里面，不要重复建议）
3. docs/ironmarshal/AI-DESIGN.md（战略/战术/经济三层设计）
4. bots/ironmarshal-bot/src/decision.rs（纯决策核心 + Rules table）
5. bots/ironmarshal-bot/src/strategy.rs、crisis.rs、economy.rs、tactics.rs

当前状态：1v1 冷酷苏/尤存活、盟军 limbo（建筑0）；4v4 冷酷未赢。
盟军死链：实验室后光棱/幻影 0、替代 MCV 窗口守不住、第三站点守不住。

审查任务（按优先级，每条给：文件:行号、证据、影响、建议改法、预期 bench 变化）：
A. 决策死亡：对照 RULES.md，找决策前提不可达/门槛永不对齐/队列互堵的路径，
   特别是盟军实验室→光棱/幻影、depot→替代MCV 两条链还有没有断点。
B. 规则漏洞：RULES.md 前置图与代码 prereqs_of 是否一致；有没有兵种/建筑
   前置写错、漏写，或决策查表没覆盖的排队路径。
C. 战略盲区：进攻集结、局部兵力比判断、侦察记忆推断、多线调度、危机转移
   目的地质量——哪一处是 4v4 赢冷酷的最大杠杆？给出可证伪的假设和
   最小实验设计（改什么、跑什么 bench、什么数字算证实/证伪）。
D. 计数器缺口：哪些机制没有触发/成功/退出计数，导致"改了不知道有没有用"。

红线（违反即报告作废）：不建议改确定性核心/兼容指纹/默认关开关；
不建议透雾、经济作弊；不重复 BENCH 已否方案；不建议无计数器的改动。

搜索约束：沙箱 grep 全仓约 30 秒超时。只在 bots/ironmarshal-bot/src/ 与
docs/ironmarshal/ 内搜索，单次搜索设超时，禁止全仓 grep / 无范围 find。
增量落盘：审查边做边写 docs/ironmarshal/AI/CRITIC-REVIEW-<日期>.md，
每节完成即落盘；最终报告引用该文件。
验收：每条发现必须有文件:行号+证据；无证据的猜测单独标注"未验证"。

输出格式：先一句话结论（最大杠杆是什么），再 A/B/C/D 分节，
最后给"下一轮只做一件事"的推荐和理由。不要泛泛而谈，每条必须落到代码行。
```

## 模板二：DS-1214 / MiniMax-M4 批量消融执行（复制整段，一次性大任务）

```text
你是 IronMarshal（仓库 D:\temp_desktop\Proj\IronMarshal）的 bench 执行员。
任务是跑量产出数字，不是做设计决策。设计假设由 Logan/Muse 给定，你只执行+记录。

开工前读：docs/ironmarshal/BENCH.md 最近 200 行（已否方案不要重跑）、
docs/ironmarshal/RULES.md。本轮假设：<在此填：改哪个参数/机制、预期方向>。

执行规范：
1. 从最新 main 开 feature/<主题> 分支，永不直接提交 main。
2. 构建：cargo 用真实工具链
   C:\Users\likr\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe，
   RUSTC 设同目录 rustc.exe，--target-dir 复用
   D:\temp_desktop\Proj\IronMarshal\target\owned-worktrees\be1aa32cc7dfe9a8。
   （~/.cargo/bin/cargo.exe 是软链，SSH/部分会话执行不了。）
3. 单项消融：一次只改一个变量，与基线同种子同地图对比；变差回退并记录，
   不要叠改动找补。
4. 新机制必须有触发/成功/退出计数器；计数为零只能报"未验证"，不能报"有效"。
5. 验收矩阵（每轮必跑）：1v1 冷酷 amazon 苏/盟/尤、4v4 Death seed1/seed7、
   amazon 普通 seed1/7/13、audit 全零、ops_max < 500k（软帽 450k）、
   flat120 默认关 crossing 84/4/112 且 final_hash cd280674714a981d、sim=0。
6. 结果追加 docs/ironmarshal/BENCH.md（诊断/消融/数字/遗留），
   ROADMAP.md 同步状态。提交推 feature 分支，不建 PR、不合并。
7. 部署：游戏进程在跑时不覆盖 exe/wasm；未跑才覆盖 fast Bots\ 与仓库根 Bots\，
   冒烟 amazon 3000 tick stopped=no、audit 全零。

红线：不改确定性核心（定点/种子RNG/稳定ID/寻路预算）、不改兼容指纹逻辑、
不改寻路默认关、不碰原版游戏素材（C:\games\Red\red2 只读引用）、
不透雾不经济作弊、audit 必须全零。

搜索约束：沙箱 grep 全仓约 30 秒超时。只在 bots/ironmarshal-bot/src/ 与
docs/ironmarshal/ 内搜索，单次搜索设超时，禁止全仓 grep / 无范围 find。
增量落盘：每项消融跑完立即把数字追加 BENCH.md 并阶段提交推送，
不要攒到最后；中途断了已落盘部分有效。
一次性任务：本模板整段交完，中途不要停下来问小问题；拿不准的按红线保守处理
并在报告标注。

报告格式：基线数字 → 每项消融数字（保留/回退）→ 验收矩阵 → 分支名与提交号 →
遗留。数字如实，目标未达就写未达，不要粉饰 limbo 为存活。
```

## 模板三：DS 日志/矩阵分析（便宜活，复制整段）

```text
分析 IronMarshal 的 bench 日志/CSV（路径：<填>）。只分析不改代码。
输出：1) 每席死亡帧与死因分类（经济停摆/转移失败/构成打不过/被推平）；
2) 计数器为零的机制清单（未验证项）；3) 与上一轮基线的逐项 diff 表；
4) 异常值标注（混沌离群 vs 真回归，说明判断依据）。
不要给设计建议，只给数字和分类。
```

---

## 红线清单（所有外部 agent 通用）

1. **确定性核心**：定点数/精确舍入、种子化模拟 RNG、稳定 ID 全序、寻路预算按
   展开步数、迭代顺序与线程数无关——不许改。
2. **兼容指纹**：IronMarshalConfig 指纹、存档/回放/联机身份逻辑不许改；
   默认关四组 final_hash 必须逐字不变（flat120 `cd280674714a981d` 等）。
3. **寻路默认关**：Logan 2026-12-26 决定保持默认关，opt-in 开关不许改默认。
4. **公平定位**：Visible 自限、玩家经济、audit 全零；不学透雾/收入加成。
5. **素材**：原版游戏素材只读引用，不进仓库、不传输、不分发。
6. **分支规范**：从最新 main 开 `feature/<主题>`；永不直接提交/推送 main；
   PR base 必须是 `li589/IronMarshal` 的 main（GitHub 默认带到上游
   YuriPlanet/vera20k，每次核对）；合并由 Logan 点击。
7. **部署**：游戏在跑不覆盖 exe/wasm；部署后冒烟 audit 全零。
8. **许可证**：GPL-3.0-only + VERA20K LEGAL.md 附加条款，标注改版、不冒充上游。

## bench 验收口径（统一）

- 种子固定、同地图同命令可复现；单种子结论防过拟合，关键改动多种子。
- limbo（建筑0/对象0跑满）≠ 功能存活，报告必须区分。
- 计数为零 = 未验证；变差回退并记 BENCH，不叠改动找补。
- ops_max 硬帽 500k、软帽 450k；超软帽要注明。
- 默认关 hash 不变是"没改坏原版行为"的硬证据，每轮必查。

## 额度使用建议

1. 强模型（Gemini-4-Hydrogen 超高 / Kimi-K3.1-Pro / Neon / Carbon）先跑模板一
   审查，产出最大杠杆假设（一次用好，胜十次调参）。
2. DS-1214 / MiniMax-M4 按假设跑模板二消融矩阵，数字回 Logan/Muse 决策。
3. 日志分析、矩阵整理这类便宜活全给 DS/MiniMax（模板三），不占强模型额度。
4. Tabbit GPT 额度太少基本不用；真用只交一次性大任务，吃"额度耗尽正在跑
   不终止会跑完"规则，任务必须带增量落盘+验收标准。
5. 所有产出先过 BENCH 已否清单，避免重复烧额度在死路上；
   所有任务约束搜索范围/超时，防沙箱全仓 grep 30 秒超时烧掉一轮。
