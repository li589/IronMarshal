# IronMarshal bench

`sim-bench` 加了 IronMarshal 自己的 `--scenario crossing` 受控对穿场景：
两个被动势力在 `--crossing-a x,y` 与 `--crossing-b x,y` 两端出生，全体移动
（非攻击移动）到对面中心。输出到达数（`--arrive-radius` 格内，默认 6）、
完成 tick、卡死量（未到达且 300 tick 未换格的单位，峰值与单位·tick 总量），
并复用上游的 `path_batch` 寻路统计与 `final_hash` 确定性校验。

坐标是等距菱形格 (rx, ry)，方图上两端沿 rx-ry 轴取点，不是屏幕横轴；
中心不在活地形附近会直接报错。

## 基线（2026-12-24，main d9dc3d0383，种子 0x5EED0001）

Death.mmx march，2 家 2000 坦克，3600 tick，`--return-at 1800`：
寻路请求 388,074，只答复 107,457，延后 280,617（72%），
A* 展开 1.65 亿步（urgency-1 重寻路占 82%），帧均 2.69ms，
final_hash `2f0564cb3d487924`。

flat120（`tools.scale_map --size 120`）crossing，
`--crossing-a 40,80 --crossing-b 80,40`，200 辆 MTNK，3600 tick：
到达 84/200，死亡 4，峰值卡死 112 且不再恢复（开阔平地对穿即死锁），
寻路请求 8,874，延后 809，展开 5,018,525 步，
final_hash `cd280674714a981d`。

以后寻路改动（M3 拥堵代价、M4 瓶颈调度）都跟这两组数字 A/B：
到达数与完成 tick 上升、卡死量与延后请求下降，才算有效。

零售桥地图（crossing 启动时打印 bridge_cluster 桥格簇，方便选两端）：

- BayOPigs.mmx 桥 110,135..113,151（宽桥），两端 111,128 ↔ 111,158，
  100 MTNK，3600 tick：到达 95/100，死亡 3，峰值卡死 5，
  final_hash `e9dac7df8fbd5f9f`。
- Potomac.mmx 桥 81,47..86,50（窄桥），两端 76,48 ↔ 91,48，
  100 MTNK，3600 tick：到达 20/100，死亡 6，峰值卡死 75，
  寻路请求 26,124，展开 3,277 万步，
  final_hash `3f9a6226fb213b17`。

宽桥基本通畅，窄桥对向即堵死——M4 瓶颈方向调度的靶场就是 Potomac 这组。
