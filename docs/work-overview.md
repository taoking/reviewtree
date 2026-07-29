# ReviewTree 工作内容介绍

## 产品定位

ReviewTree 是本地优先、单用户的复习任务桌面应用。它以无限层级的知识树组织学习主题，并把节点状态、进度、备注与学习时长保存到本机 SQLite。当前发布目标为 macOS Apple Silicon；不提供账号、云同步、网络服务或 AI 功能。

## 用户可完成的工作

- 建立、重命名、移动、删除无限层级的学习节点；通过键盘或拖放调整结构。
- 使用蓝色知识树图标启动应用；macOS 窗口关闭会先保障备注保存，成功后退出。
- 在节点上维护状态、进度与备注；备注会在停止输入 700ms 后自动保存，切换节点或关闭窗口前会再尝试保存。
- 开始/停止计时、手动补录时长，编辑或删除单条学习记录，并查看节点与子树累计时长。
- 导入 Markdown 大纲、CSV 节点表，或用 JSON 完整恢复一份 ReviewTree 备份；导入和删除前会自动产生保护备份。
- 搜索标题或备注，定位并展开结果的祖先路径。

## 技术组成与边界

| 层 | 技术与责任 |
| --- | --- |
| 界面 | React 19、TypeScript strict、Vite；`src/` 下只经 `api.ts` 调用 Tauri 命令 |
| 桌面壳 | Tauri 2；`src-tauri/src/lib.rs` 注册命令、初始化数据目录和失败日志 |
| 业务 | Rust；`services.rs` 处理节点、学习记录、搜索、备份和导入，`domain.rs` 放纯规则 |
| 数据 | SQLite + `rusqlite` bundled；迁移位于 `src-tauri/migrations/` |
| 质量 | Vitest、ESLint、Rust test/Clippy、GitHub Actions macOS CI |

数据默认位于 `~/Library/Application Support/com.reviewtree.desktop/`：`reviewtree.sqlite3`、`backups/` 和 `logs/reviewtree.log`。调试时不要直接改动用户现有 SQLite 文件。

## 关键产品约束

1. JSON 是完整备份，后端和界面都只接受 `replace`（界面文案为“完整恢复”）；它会替换节点、学习记录和设置。
2. Markdown 只允许新增；CSV 允许新增或按稳定 ID 更新。所有导入必须先预览。
3. 状态/进度必须一致：未开始为 0，进行中为 1–99，完成为 100；暂停、跳过可保留有效进度。
4. 多步骤导入与完整恢复在一个事务中运行；写入前必须生成保护备份。CSV 会先校验导入后的完整父子图，循环、孤儿和自引用不会进入写入阶段。
5. 大数据路径不可退化：bootstrap 不返回全部学习记录，记录按当前节点分页；搜索使用参数化 SQL 并限制为 50 条；树必须保持窗口化渲染。
6. 学习记录编辑只支持时长和说明，结束时间固定；后端错误日志达到 5MB 时仅保留一份轮转归档。

## 当前版本与发布物

- 版本：`0.2.1`
- macOS arm64 DMG：`release/ReviewTree-0.2.1-macos-aarch64.dmg`
- SHA-256：`b7bb7b65922e00a8fc8a6ccd7a207250ebd93a196bd40f221d1b410e70e266b5`
- 发布包尚未使用 Apple Developer 证书签名或公证；首次启动可能需要用户在 macOS 隐私与安全性中手动允许。

具体开发、打包和验证命令见 [开发说明](development-guide.md)，本次交接状态见[交接日志](handoff-log.md)。
