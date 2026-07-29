# 性能基线

## 场景与方法

基准由 Rust 的忽略测试 `performance_baseline_for_large_local_library` 生成：10,000 个根节点、50,000 条学习记录，每个节点关联 5 条 60 秒记录。随后测量：

1. `bootstrap`：读取节点统计与活动计时器，不传输任意学习记录；
2. `search_nodes("Node 9999")`：参数化 SQL 候选筛选、最多 50 条结果与最小结果对象组装。

命令：

```bash
(cd src-tauri && cargo test performance_baseline_for_large_local_library -- --ignored --nocapture)
```

## 2026-07-29 基线

| 项目 | 结果 |
| --- | ---: |
| 数据规模 | 10,000 节点 / 50,000 记录 |
| bootstrap | 66ms |
| 搜索 | 75ms |
| 总测试耗时 | 0.62s |

结果来自本机 debug 测试环境，不可视为跨机器的 SLA。后续优化应以同一命令作回归对比，关注数量级变化。前端树采用固定 34px 行高和 overscan=8 的窗口化渲染，因此不会把全部节点行挂入 DOM；学习记录按当前节点每页 30 条获取。
