# 数据模型与迁移

迁移文件为 `src-tauri/migrations/001_initial.sql`。每次迁移在 `schema_migrations` 记录版本；已有数据库会在启动迁移前复制 SQLite 快照。

| 表 | 作用 | 关键约束 |
| --- | --- | --- |
| `nodes` | 知识树节点 | 非空标题、进度 0–100、固定状态/模式、父节点外键、同级排序索引 |
| `study_sessions` | 独立学习记录 | 正时长、关联节点级联删除 |
| `active_timer` | 唯一活动计时器 | 固定 `id=1`、关联节点受限删除 |
| `app_settings` | 少量界面设置预留 | 不保存业务数据 |
| `schema_migrations` | 已应用迁移 | 版本唯一 |

`own_progress` 是用户输入，汇总不会覆盖它。`calculated_progress` 是运行时展示值：`children` 模式平均所有未跳过的直接子节点展示进度；无有效子节点时回退自身进度。累计时长等于直接记录加所有后代记录。
