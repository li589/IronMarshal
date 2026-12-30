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
