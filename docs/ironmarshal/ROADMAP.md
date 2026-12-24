# IronMarshal（铁帅）路线图

IronMarshal 是 [VERA20K](https://github.com/YuriPlanet/vera20k) 的一个开源 fork，
目标是在不破坏原版手感与确定性锁步的前提下，系统性改善大部队寻路的拥堵问题
（桥、窄路、基地出口在单位很多时堵死），并在此之上提供可扩展的 AI 指挥官与
单机调试工具。

本项目是改版 fork，不是 VERA20K 官方发行；与上游的关系、许可证与品牌说明见
仓库根目录 README 顶部声明与 `LEGAL.md`。原版游戏素材需自备，本项目不分发任何
原版素材。

## 四层划分

| 层 | 内容 | 主要切入点 |
| --- | --- | --- |
| engine-patch | 寻路拥堵治理（核心） | `src/sim/pathfinding/`（Corridor A*）、`src/sim/movement/`（跟车/文件顺序/请求批处理） |
| ai-bot | AI 指挥官 | VERA Wasm bot 座位（`crates/wasm-ext`、`src/sim/ext_modules/`），随 fork 发布给玩家 |
| trainer | 单机/离线调试面板 | 扩展现有 `src/sim/cheats.rs` CheatFlags 与 Cheat Panel，仅离线、关回放、不进联机 |
| bench | 量化拥堵场景 | `sim-bench` / `vera20k-play` 无头场景，固定种子 A/B 对照 + frame hash 回归 |

## 硬约束（所有寻路改动必须遵守）

- **独立 opt-in + 自有兼容身份**：改变寻路结果的改动必须有自己的开关并进入
  模拟配置哈希，默认行为与上游一致；不藏在 build feature 后面。
- **确定性**：定点/精确舍入数值、种子化 `SimRng`、稳定 id 全序平局裁决、
  寻路预算按展开步数计；`src/architecture_guards/` 守卫必须全绿。
- **预约类状态必须是模拟状态**（可存档、可哈希、全端同序提交），不能是本地缓存。
- **准入不变**：拥堵信息只影响成本估计，不授予进格准入；格子准入仍走
  `classify_foot_entry_step`。

## 堵车治理方案（按性价比排序）

1. **拥堵代价增强**：在现有 code-2 链计价（`core.rs::code2_multiplier`）之上
   加区域拥堵场成本，让后队自动分流平行路线。只改成本，不改准入/移动规则。
2. **瓶颈单行道/批次调度**：给桥跨、窄口加跨帧方向承诺，单方向放行、
   入口外排队、超时/队长触发换向。直接治桥上对向顶牛。
3. **优先级与让行**：按任务/兵种分级，低优先级在瓶颈入口延迟或让行，
   带老化机制防饿死。与方案 2 组合。
4. **预约表（瓶颈格限定）**：提前预约未来帧的瓶颈格。用 bench 数据决定是否需要。
5. **流场（tiled flow field）**：大规模同目的地行军的终局方案，按上游
   pathfinding README 的落地条件做独立 opt-in 模式。仅在 1–3 不够时启动。

横切优化：寻路请求洪泛治理（`path_batch.rs` 去重/合并/延期公平性）。

## 里程碑

- [x] **M0 基线**：fork 建立，开发机构建通过（fast profile），游戏可正常进入。
- [ ] **M1 bench 骨架**：桥对向、窄路隘口、大规模行军三个场景脚本化，
  指标自动采集（完成时间、瓶颈吞吐、卡死单位·tick、重寻路请求/答复、
  frame hash 确定性校验）。
- [ ] **M2 诊断叠层**：trainer 加拥堵热力与瓶颈状态显示（离线 only）。
- [ ] **M3 拥堵代价 v1**：opt-in 开关 + 区域拥堵场，bench A/B 有可测改善且无回归。
- [ ] **M4 瓶颈方向调度 v1**：桥跨方向承诺 + 交替批次，桥对向不再死锁。
- [ ] **M5 ai-bot 最小闭环**：Wasm bot 跑通开局→生产→出兵→进攻完整对局。
- [ ] **M6 评估预约表/流场**：用 M3/M4 数据决定是否启动 spike。

## 品牌与发布清单（发布前必须完成）

- [ ] 替换上游品牌美术（README hero 图、截图、图标、启动画面等独立品牌资产）
- [ ] 二进制/窗口标题/关于页改名 IronMarshal，保留上游归属说明
- [ ] README 中上游下载链接、徽章、社区链接改为本项目或明确标注为上游
- [ ] 发布包不含任何原版素材；`VERA.INI` 等本机配置不进仓库

## 工作流

- `main` 只跟上游同步，不直接提交；改动开 `feature/<主题>` 分支，
  验证后 PR 合回本 fork 的 `main`。
- 构建/测试走 `python -m tools.cargo_run -- <cargo 参数>`
  （该脚本只接受 build/test/check/clippy/rustc；运行直接执行
  `target/fast/vera20k.exe` 或用普通 `cargo run`）。
- 同步上游：`git fetch upstream` 后 merge/rebase；上游活跃，动手前先复核切入点。
