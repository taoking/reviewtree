# ReviewTree 稳定性与数据安全轮次计划

> 状态：完成。范围：稳定性、数据安全、高频交互与性能；不新增云端、账号、AI 或复习算法。

## Phase 1：JSON 恢复安全（P0）

- 前后端强制 JSON 仅能使用 `replace`。
- 导入预览接收策略与目标节点，展示恢复/替换的节点、记录和设置数量。
- 完整恢复使用事务、恢复前备份，并以测试验证失败不改动现有数据。

## Phase 2：可靠编辑与快速新增（P1）

- 备注采用 dirty/saving/saved/error 状态、700ms 防抖、顺序保护、切换前 flush。
- 标题保存失败保持编辑状态；临时新增节点在确认前不写数据库。
- 新增后自动进入标题输入，Enter 连续新增，Escape 取消空节点。

## Phase 3：树焦点与业务一致性（P1）

- 树使用 roving tabindex、ARIA 和按键焦点管理。
- 取消新增/移动子节点时的自动进度模式覆盖。
- JSON、Markdown、CSV 共用状态/进度一致性校验。

## Phase 4：数据加载与 SQL 性能（P1）

- bootstrap 不再返回所有学习记录；按节点分页读取。
- 搜索使用 SQL 限制字段与数量；删除统计使用递归 CTE。
- 节点编辑和时间记录优先局部更新；进度输入 onBlur 保存。

## Phase 5：大树虚拟滚动（P1）

- 用固定行高 windowing 渲染可见行。
- 键盘选择、搜索定位与新增编辑会滚动到目标项。
- 提供 10,000 节点 / 50,000 记录基准与性能报告。

## Phase 6：学习记录修正与质量收尾（P2）

- 学习记录编辑、删除与聚合刷新。
- GitHub Actions、最小本地日志、文档与手动验收记录。
- 验证 macOS arm64 构建并发布新版 DMG。

## 验证记录

- 2026-07-29：`cargo test performance_baseline_for_large_local_library -- --ignored --nocapture` 通过；10,000 节点 / 50,000 条记录下 bootstrap 为 66ms、搜索为 75ms（本机 debug 测试环境，结果仅作回归基线）。
- 前端 `npm run check && npm run lint && npm run test`：4 个测试文件、6 个测试通过。
- Rust `cargo test && cargo clippy -- -D warnings`：16 个测试通过、Clippy 通过。
