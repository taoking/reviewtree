# 架构说明

```text
React UI
  ├─ components/：树、详情、导入预览
  ├─ domain/tree.ts：可见树、祖先展开、时长格式化
  └─ api.ts：唯一 Tauri 调用入口
          ↓ invoke
Rust Tauri commands (src-tauri/src/lib.rs)
  ├─ services.rs：节点、计时、搜索、备份、导入事务
  ├─ domain.rs：标题、状态/进度、路径、循环规则
  ├─ import_export.rs：JSON / Markdown / CSV 适配器
  └─ db.rs：SQLite 连接、外键、迁移与数据库快照
          ↓
SQLite + backups/*.json
```

所有 SQLite 连接都启用 `PRAGMA foreign_keys = ON`。批量导入和恢复使用事务；任何一步失败都会回滚。唯一活动计时器使用 `active_timer(id=1)`，因此应用退出后可恢复并让用户停止保存或放弃。

启动只读取节点统计和活动计时器；学习记录由详情面板按当前节点、每页最多 100 条读取。服务层构建直接子节点索引、时长 memo 与展示进度，避免 N+1 查询。搜索先以参数化 SQL 筛选并限制为 50 个 ID，再返回最小结果字段；删除统计与删除本身均使用递归 CTE。

前端树采用固定行高窗口化渲染，并在键盘选中、搜索定位或临时新建时滚动到目标行。`lib.rs` 会将 Tauri 命令失败的时间与错误摘要追加到应用数据目录的 `logs/reviewtree.log`。
