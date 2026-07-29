# ReviewTree

ReviewTree 是本地优先的桌面复习任务记录工具：以无限层级知识树组织主题，并将状态、进度、备注与学习投入时间保存在本机 SQLite。

## 当前功能

- 创建、编辑、删除树节点；双击树节点可改标题，支持键盘导航、缩进/提升。
- 状态与进度联动；父节点可手动设置或按直接子节点自动汇总。
- 拖放节点到另一节点下以改变父级，并阻止循环关系。
- 记录备注、开始/停止计时、活动计时器恢复、手动补录和祖先累计时长。
- 标题与备注全局搜索并定位完整路径。
- Markdown 大纲、JSON 完整备份、CSV 节点表的预览导入与导出。
- 导入、完整恢复、删除前自动 JSON 保护备份；数据库迁移前数据库快照。

## 技术栈

Tauri 2、Rust、SQLite（`rusqlite` bundled）、React 19、TypeScript strict、Vite、Vitest、ESLint。

## 环境要求与命令

需要 Node.js 22+、Rust stable 与 macOS Xcode Command Line Tools。

```bash
npm install
npm run tauri dev
```

```bash
npm run check
npm run lint
npm run test
npm run build
(cd src-tauri && cargo test)
npm run tauri build
```

## macOS 发布包

Apple Silicon（arm64）DMG 位于 [`release/ReviewTree-0.1.0-macos-aarch64.dmg`](release/ReviewTree-0.1.0-macos-aarch64.dmg)。

```text
SHA-256: 5b79f37879249fa2f0fbefb5a160bd989b455e8352b3e2fef9531b84fb1d43f6
```

## 数据位置

macOS 默认目录：`~/Library/Application Support/com.reviewtree.desktop/`。

- SQLite：`reviewtree.sqlite3`
- 自动备份：`backups/`
- 日志目录：`logs/`

界面底部会显示当前数据库与备份目录。应用运行时不要手动修改 SQLite 文件。

## 已知限制

- 学习记录当前可创建和查看；编辑、删除单条记录会在下一轮补齐。
- 拖放以“放入目标节点作为子节点”为主；精确的同级拖放排序是后续增强。
- 备注按纯文本保存并可包含 Markdown；目前没有渲染预览面板。
- `app_settings` 已迁移，主题遵从系统，但还没有独立设置页和日志查看器。

参见 [架构](docs/architecture.md)、[数据模型](docs/data-model.md)、[导入说明（供 Codex 使用）](docs/importing-learning-tasks.md)、[导入导出格式](docs/import-export-format.md) 和 [手动验收清单](docs/manual-test-checklist.md)。
