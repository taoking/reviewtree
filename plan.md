# ReviewTree 实施计划

> 状态：0.2.0 已合并；0.2.1（应用图标与窗口关闭修复）已发布至 `main`，CI 已通过。最后更新：2026-07-29。

## 范围与默认决策

- 从空仓库初始化 Tauri 2、React、TypeScript、Vite、SQLite 桌面应用。
- 后端采用 Rust + `rusqlite`，数据库、迁移、业务服务和文件导入导出均在 Tauri 命令层；前端不直接访问 SQL。
- 本轮以 macOS 开发为目标；跨平台构建由 Tauri/Rust 工具链提供，但不会在当前 macOS 环境伪造 Windows/Linux 验证结果。

## 阶段

1. **应用骨架与数据层**（完成）：初始化工程、迁移、Repository、节点 CRUD 与基础测试。
2. **知识树**（完成）：树展示、可靠编辑保存、临时新建、状态/进度、删除、虚拟滚动和键盘操作。
3. **移动与搜索**（完成核心）：父级拖放、循环保护、筛选、搜索定位；精确同级拖放排序后续增强。
4. **学习时间**（完成）：持久化活动计时器、补录、分页记录、单记录编辑/删除与聚合。
5. **导入导出与保护**（完成）：Markdown/JSON/CSV、预览、事务、自动快照与恢复。
6. **质量收尾**（完成）：测试、文档与 macOS 构建验证。
7. **稳定性与数据安全第二轮**（完成）：详见 `docs/next-round-plan.md`。
8. **0.2.0 合并前修复**（完成，已合并 `main`）：CSV 最终图校验、编辑草稿同步、临时节点提交与日志轮转，详见 `docs/pre-merge-fix-plan.md`。
9. **应用外观与关闭可靠性**（完成，已推送 `main`）：替换默认图标；同步拦截原生关闭事件，保存成功后显式关闭；已完成 0.2.1 macOS 发布包更新与 CI 验证。

## 验证记录

- `npm run check`、`npm run test`、`npm run lint`、`npm run build`：通过（2026-07-29）。
- `cd src-tauri && cargo test`：21 个测试通过，1 个性能基准默认忽略（2026-07-29）。
- `npm run tauri build`：通过，已生成 arm64 `.app` 与标准 DMG；发布目录中的同版本 DMG 已由该最终构建覆盖。
- `hdiutil verify release/ReviewTree-0.2.1-macos-aarch64.dmg`：通过；DMG 已构建但尚未 Apple 签名或公证。
- 已新增供后续 Codex 使用的 `docs/importing-learning-tasks.md`，明确 Markdown/CSV/JSON 导入流程与安全边界。
