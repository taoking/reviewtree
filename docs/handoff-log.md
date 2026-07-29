# 交接日志

> 最后更新：2026-07-29。供后续 Codex 在继续迭代前快速读取。

## 当前交接状态

| 项目 | 状态 |
| --- | --- |
| Git 分支 | `main` |
| 最新提交 | 以 `git log -1 --oneline` 为准；0.2.1 图标与关闭修复已发布 |
| PR #1 | [#1](https://github.com/taoking/reviewtree/pull/1) 已合并至 `main` |
| GitHub CI | PR #1 的两次 `verify` macOS 工作流均成功；[0.2.1 的 main CI](https://github.com/taoking/reviewtree/actions/runs/30446630983) 已成功 |
| 工作区 | `reviewtree_next_round_codex_prompt.md` 与 `reviewtree_pre_merge_fix_codex_prompt.md` 是本地需求输入，不应默认加入提交 |
| 版本 / 包 | `0.2.1` / `release/ReviewTree-0.2.1-macos-aarch64.dmg` |

PR #1 已按用户授权合并 `main`；0.2.1 也已按用户要求直接推送 `main` 并通过 CI。之后的新需求应从最新 `main` 建立 `agent/<描述>` 分支；不得自行删除本地需求文件。

## 本轮合并前修复

- CSV append/upsert 在写入前构造最终节点图，统一拒绝重复 ID、孤儿、自引用和跨行循环；预览与执行共用导入计划，数量保持一致。
- NodeDetail 在同节点刷新时保护 dirty/saving/error 草稿，clean/saved 状态可同步服务端；切换节点会作废旧备注与学习记录请求。
- 临时节点输入使用同步锁避免 Enter、blur 和快速连按造成重复创建；Enter 成功后连续创建同级，blur 成功后结束，失败可保留标题重试。
- 错误日志在达到 5MB 时轮转为单个 `reviewtree.log.1`；学习记录编辑限制已在 README 和手动清单中明确。

## 合并后的外观与窗口修复

- `src-tauri/icons/reviewtree-icon.svg` 是可维护的源图标；构建时同步生成 `icon.png` 与 macOS `icon.icns`。
- `src/lib/safeWindowClose.ts` 以同步拦截、异步 flush、带重入保护的二次 `close()` 修复 macOS 左上角红色关闭按钮；单元测试覆盖成功、失败和重复请求。

## 已完成的第二轮工作

### 数据安全与导入

- JSON 导入在前端和 Rust 服务层都强制为完整恢复；预览显示待恢复和被替换的节点、学习记录、设置数量。
- 完整恢复在事务内执行，恢复前产生保护备份；失败回滚、JSON 策略、预览语义均有 Rust 测试。
- Markdown、CSV、JSON 共用状态/进度一致性校验。

### 高频编辑与树交互

- 备注具备 `dirty/saving/saved/error` 状态、700ms 防抖、串行写入、防止旧请求覆盖新内容、失败重试，以及节点切换/窗口关闭前 flush。
- 标题保存失败保留编辑内容；新节点先显示临时输入行，空标题或 Escape 不落库，Enter 可连续创建。
- 树采用 roving tabindex、ARIA treeitem 属性、方向键/F2/Delete/Tab/Shift+Tab；输入框内按键不会触发树操作。
- 采用固定 34px 行高、overscan=8 的窗口化渲染；选中和新建会滚动到目标附近。

### 数据加载、记录与质量

- `bootstrap` 不再传回全部学习记录；`list_node_sessions` 仅分页读取当前节点，单页默认 30、后端上限 100。
- 增加学习记录编辑和删除；变更后刷新节点与祖先的聚合时长。
- 搜索使用参数化 SQL 和 50 条限制；删除统计和删除执行使用递归 CTE。
- 新增命令失败日志 `logs/reviewtree.log`、性能基准、开发说明、CI、前端与 Rust 测试；日志现具 5MB 单副本轮转。

## 已知限制与建议优先级

1. 同级拖放排序尚未实现；当前拖放语义是“放入目标节点作为子节点”。
2. 备注允许 Markdown 文本，但没有预览渲染面板。
3. 学习记录暂不能编辑日期或结束时间，仅能编辑时长和说明。
4. 没有设置页或应用内日志查看器。
5. DMG 未签名、未公证；若准备面向普通 macOS 用户发布，应先获得 Apple Developer 签名/公证权限，再补充发布流水线。

继续开发时，先确认用户要处理哪一项，再更新 `plan.md` 与对应测试。任何会改变导入、恢复、删除或数据库迁移行为的改动，都必须补充事务/回滚测试和手动验收项。

## 已执行验证

以下命令在 2026-07-29 的本机环境通过：

```bash
npm run check
npm run lint
npm run test       # 5 个测试文件、14 个测试
npm run build
(cd src-tauri && cargo fmt --check)
(cd src-tauri && cargo test)  # 21 通过，1 个性能基准默认忽略
(cd src-tauri && cargo clippy -- -D warnings)
(cd src-tauri && cargo test performance_baseline_for_large_local_library -- --ignored --nocapture)  # bootstrap 69ms，搜索 80ms
hdiutil verify release/ReviewTree-0.2.1-macos-aarch64.dmg
```

0.2.1 DMG 完整性校验通过，内置 ICNS 已与仓库图标逐字节比对一致；窗口关闭路径有 3 项单元测试覆盖成功、失败和重复请求。因本机 UI 自动化管道启动失败，未把 0.2.1 左上角红色按钮的真实点击验收标为完成。DMG 为 ad-hoc 签名，尚未 Apple 公证。

## 后续 Codex 的最小启动流程

1. 阅读根目录 `README.md`、`plan.md`、本文件和 [开发说明](development-guide.md)。
2. 先运行 `git status -sb`，辨别用户已有改动与本次任务范围。
3. 修改前先补/调整计划；修改后运行与改动匹配的前后端测试，提交前运行完整检查。
4. 需要发布时，更新三个版本号（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`），重新构建 DMG、计算 SHA-256、更新 README，并在 GitHub 创建草稿 PR。
