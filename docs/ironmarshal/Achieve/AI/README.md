# AI 协作文件夹

外部 agent（DS / Tabbit 等）与 Muse 的过渡与分析材料统一放这里，方便人和 agent 干活。

## 文件清单

- `EXTERNAL-AGENTS.md` — 提示词模板：分工、critic review 模板、批量消融模板、日志分析模板、红线与 bench 口径。桌面副本 `IronMarshal-EXTERNAL-AGENTS-提示词模板.md` 与此同步。
- `SIMPLE_SUGGEST.md` — Logan 根据外部分析整理的建议（2026-12-29）。
- `Analysis.pdf` — 外部分析原文 PDF（2026-12-29）。

## 用法

1. 先读 `EXTERNAL-AGENTS.md` 的分工与红线，再读 `../RULES.md`、`../BENCH.md` 末尾已否清单，防重复烧额度。
2. 强推理模型做只读 critic review 产假设，DS 做批量消融产数字，Muse 守确定性/兼容/部署红线。
3. 新的分析、审查、过渡材料都放本文件夹，文件名带日期；结论落地后回写 `../BENCH.md` / `../ROADMAP.md`。