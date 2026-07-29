# ReviewTree 开发说明

## 项目边界

ReviewTree 是离线、单用户的 macOS 桌面应用。数据只保存在本机 SQLite；本项目不接入账号、云同步、AI 服务或网络业务。新功能应优先保持 Tauri 命令层为唯一的数据读写入口，React 不能直接访问数据库。

## 目录与职责

| 位置 | 职责 |
| --- | --- |
| `src/` | React 界面、树窗口化渲染、详情编辑、导入预览与 Tauri 调用封装 |
| `src-tauri/src/services.rs` | 节点、学习记录、搜索、备份、导入导出等业务与 SQL |
| `src-tauri/src/domain.rs` | 标题、状态/进度、路径和循环关系等纯规则 |
| `src-tauri/src/import_export.rs` | JSON / Markdown / CSV 解析、校验和导出 |
| `src-tauri/migrations/` | SQLite 初始结构与后续迁移 |
| `docs/` | 架构、格式、手动验收、性能及本说明 |

## 本地启动与验证

要求：Node.js 22+、Rust stable、macOS Xcode Command Line Tools。

```bash
npm ci
npm run tauri dev
```

每次提交前按以下顺序验证：

```bash
npm run check
npm run lint
npm run test
npm run build
(cd src-tauri && cargo fmt --check)
(cd src-tauri && cargo test)
(cd src-tauri && cargo clippy -- -D warnings)
```

大数据回归基准不会默认执行；需要时运行：

```bash
(cd src-tauri && cargo test performance_baseline_for_large_local_library -- --ignored --nocapture)
```

它会构造 10,000 个节点和 50,000 条学习记录，测量 bootstrap 与搜索。数值受机器和 debug/release 模式影响，使用 `docs/performance-report.md` 的同类基线对比即可。

## 数据与错误处理约定

- 任意数据库写入只能在 Rust 服务层执行，并返回可读中文错误。
- 多步骤导入和 JSON 恢复必须使用事务；恢复前、导入前和删除前必须先创建 JSON 保护备份。
- JSON 只允许 `replace`（界面显示“完整恢复”）；Markdown 只允许新增；CSV 允许新增或按稳定 ID 更新。
- CSV 新增/更新必须先构造完整的最终节点图，再统一校验重复 ID、父节点存在性、自引用和循环；校验失败不得打开写事务。预览必须复用该导入计划，显示与实际写入一致的新增/更新数。
- 导入状态/进度使用共享校验：未开始为 0、进行中为 1–99、完成为 100；暂停和跳过可保留 0–100。
- 备注使用 700ms 防抖和串行队列写入。切换节点及窗口关闭前调用 `NodeDetailHandle.flushNote()`；失败时不得丢弃内存文本。同一节点的服务端刷新只能覆盖 clean/saved 草稿，切换节点时必须作废旧请求。
- 原生窗口关闭必须同步调用 `preventDefault()`，待备注 flush 成功后以带重入保护的 `window.close()` 结束窗口；保存失败时保留窗口并显示可读提示。对应规则与测试位于 `src/lib/safeWindowClose.ts`。
- 临时节点输入行以同步 ref 防止 Enter、blur 和连续按键重复提交：Enter 成功后继续创建同级节点，blur 成功后结束创建；失败时保留标题并显示错误。
- `src-tauri/src/lib.rs` 会把命令失败摘要追加到应用数据目录的 `logs/reviewtree.log`。日志达到 5MB 时轮转为单个 `reviewtree.log.1`。不要在日志中写入完整备注、导入文件内容或其他敏感文本。

## 性能约定

- `bootstrap` 不返回学习记录；详情面板通过 `list_node_sessions` 分页加载当前节点记录。
- 搜索必须使用参数化 SQL，限制结果数量，且只向前端返回定位所需字段。
- 子树统计/删除使用递归 CTE 或现有 memo，禁止逐节点 N+1 SQL。
- 树行高保持固定；改变树组件时不得移除窗口化渲染、roving tabindex 或 ARIA 属性。

## 发布 macOS DMG

1. 修改 `package.json`、`src-tauri/Cargo.toml` 与 `src-tauri/tauri.conf.json` 的版本，三处保持一致。
2. 完成全部验证后运行 `npm run tauri build`。
3. 将生成的 arm64 DMG 复制到 `release/ReviewTree-<版本>-macos-aarch64.dmg`，计算 SHA-256 并写入 README。
4. 按 `docs/manual-test-checklist.md` 启动新打包的 `.app` 做冒烟验证。
5. 提交源码、文档、DMG 与校验值；GitHub Actions 会运行 TypeScript、Vitest、Rust 测试和 Clippy。
