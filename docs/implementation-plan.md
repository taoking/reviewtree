# ReviewTree 实施计划与完成记录

## 技术决策

- Tauri 2 Rust 命令层持有全部 SQLite 访问；React UI 不执行 SQL。
- 数据库结构由 `src-tauri/migrations/001_initial.sql` 管理，迁移记录保存在 `schema_migrations`。
- 导入导出解析器与树/状态规则在 Rust 服务层，UI 仅展示预览并提交确认。

## 阶段完成情况

1. Phase 0：空仓库初始化，已创建根 `plan.md` 和本文件。
2. Phase 1：完成 Tauri + React、SQLite 初始化、迁移、节点 CRUD、Repository 测试。
3. Phase 2：完成树展示、根/子节点、标题编辑、删除确认、详情、状态/进度、备注与键盘操作。
4. Phase 3：完成循环校验、父级拖放、Tab/Shift+Tab 层级操作、全部展开/折叠、筛选和搜索定位。
5. Phase 4：完成持久化活动计时器、启动/停止、手动补录、直接和后代时长聚合。
6. Phase 5：完成 Markdown/JSON/CSV 解析、预览、事务导入、JSON 恢复、三种格式导出和保护备份。
7. Phase 6：完成测试、检查、文档与 macOS arm64 `.app` / DMG 构建验证。

## 后续项

精确的同级拖放排序、单条学习记录编辑/删除、设置页与可浏览日志是明确的后续增强，未将其伪装成已实现功能。
