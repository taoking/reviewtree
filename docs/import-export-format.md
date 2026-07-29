# 导入导出格式

## JSON 完整备份

JSON 使用 `format: "reviewtree-backup"` 与 `version: 1`，包含节点 ID、父子关系、顺序、状态、进度、备注、原始时间、学习记录与设置。JSON 只允许“完整恢复”，校验版本、重复 ID、孤儿、循环、时长、时间顺序和状态/进度一致性；恢复前自动备份，恢复过程以单个事务执行。

## Markdown

```markdown
- Java
  - JVM
    - 内存结构
```

增强导出用 `[status=...] [progress=...]` 保存状态/自身进度，备注使用相邻 `<!-- note` 与 `-->` 块。Markdown 只交换节点，不交换学习记录。

## CSV

表头：`id,parent_id,path,title,status,own_progress,progress_mode,note,sort_order`。`path` 仅供阅读；ID 是稳定引用。CSV 使用 UTF-8 标准引号转义，因此逗号、引号与多行备注可往返。选择按稳定 ID 更新时，已有 ID 更新，其余创建。

所有导入均先预览，确认后才在一个事务中执行；导入前写 JSON 保护备份。Markdown 只允许新增，CSV 可新增或按稳定 ID 更新，JSON 只能完整恢复。CSV 在预览和执行时共用同一导入计划：会以导入后的完整树为准校验重复 ID、父节点存在性、自引用与循环，任何校验失败都不会开始写入。
