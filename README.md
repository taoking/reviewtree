# ReviewTree

ReviewTree 是本地优先的桌面复习任务记录工具：以无限层级知识树组织主题，并将状态、进度、备注与学习投入时间保存在本机 SQLite。

## 当前功能

- 创建、编辑、删除树节点；新节点在确认标题前不会写入数据库，支持键盘导航、缩进/提升。
- 使用蓝色知识树应用图标；关闭 macOS 窗口时会先完成备注保存，保存成功后可靠退出。
- 状态与进度联动；父节点可手动设置或按直接子节点自动汇总。
- 拖放节点到另一节点下以改变父级，并阻止循环关系。
- 备注 700ms 防抖自动保存、离开节点和关闭窗口前强制保存；失败时保留内容并可重试。
- 记录备注、开始/停止计时、活动计时器恢复、手动补录、单条记录编辑/删除和祖先累计时长。
- 标题与备注参数化搜索（最多 50 条）并定位完整路径；学习记录按当前节点分页加载，树支持大数据量窗口化渲染。
- Markdown 大纲、JSON 完整备份、CSV 节点表的预览导入与导出；CSV 写入前会按最终父子图校验孤儿、自引用与循环。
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

Apple Silicon（arm64）DMG 位于 [`release/ReviewTree-0.2.1-macos-aarch64.dmg`](release/ReviewTree-0.2.1-macos-aarch64.dmg)。

```text
SHA-256: b7bb7b65922e00a8fc8a6ccd7a207250ebd93a196bd40f221d1b410e70e266b5
```

该仓库构建的 DMG 尚未使用 Apple Developer 证书签名或公证；首次打开时 macOS 可能要求在“系统设置 → 隐私与安全性”中手动允许。

## 数据位置

macOS 默认目录：`~/Library/Application Support/com.reviewtree.desktop/`。

- SQLite：`reviewtree.sqlite3`
- 自动备份：`backups/`
- 日志：`logs/reviewtree.log`（仅记录后端命令失败的时间与错误摘要；达到 5MB 时保留一份 `reviewtree.log.1` 后轮转）

界面底部会显示当前数据库与备份目录。应用运行时不要手动修改 SQLite 文件。

## 已知限制

- 拖放以“放入目标节点作为子节点”为主；精确的同级拖放排序是后续增强。
- 备注按纯文本保存并可包含 Markdown；目前没有渲染预览面板。
- 学习记录编辑仅支持时长和说明；结束时间保持不变并据此重算开始时间，暂不支持直接修改日期或结束时间。
- `app_settings` 已迁移，主题遵从系统，但还没有独立设置页或日志查看界面。

参见 [工作内容介绍](docs/work-overview.md)、[交接日志](docs/handoff-log.md)、[开发说明](docs/development-guide.md)、[架构](docs/architecture.md)、[数据模型](docs/data-model.md)、[导入说明（供 Codex 使用）](docs/importing-learning-tasks.md)、[导入导出格式](docs/import-export-format.md)、[性能报告](docs/performance-report.md) 和 [手动验收清单](docs/manual-test-checklist.md)。
