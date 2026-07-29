# 将学习任务导入 ReviewTree

本说明面向后续协助导入的 Codex，以及需要自行导入资料的使用者。默认选择 **Markdown 大纲**：它易于人工阅读、可在应用内预览，并且默认只新增节点，不会覆盖已有内容。

## 推荐流程

1. 在 ReviewTree 左侧选择导入目标节点；若要导入到根目录则不选节点。
2. 点击顶部“粘贴大纲”；也可以点击“导入”并选择 `.md` 文件。
3. 粘贴 Markdown 后点击“解析预览”。
4. 确认节点数量、最大层级、解析警告和导入位置。
5. 点击“确认导入”。应用会在写入前自动生成 JSON 保护备份。

## 交给 Codex 的推荐提示词

将下面的学习任务整理为 **ReviewTree 可导入的 Markdown 大纲**。要求：

- 只输出 Markdown，不要说明文字或代码围栏。
- 每个节点使用 `- 标题`。
- 每层缩进恰好两个空格。
- 保留合理的知识层级；不要编造学习内容。
- 默认不写状态、进度或备注，除非我明确提供。

导入目标：`Java / JVM`（没有目标时写“根目录”）。

学习任务：

```text
在此粘贴任务、课程目录、笔记标题或待复习主题。
```

## 基础 Markdown 格式

```markdown
- Java
  - JVM
    - 内存结构
    - 类加载机制
  - 并发
    - synchronized
```

- 根节点不能缩进。
- 缩进表示父子关系；可使用多个根节点。
- 空标题、非列表行和异常缩进会在预览阶段提示或拒绝导入。

## 可选状态、进度和备注

需要保留状态和自身进度时，使用增强属性：

```markdown
- Java [status=in_progress] [progress=45]
  - JVM [status=completed] [progress=100]
    <!-- note
    复习内存区域、GC Roots 和常见垃圾收集器。
    -->
```

允许的状态为：

| 值 | 含义 |
| --- | --- |
| `not_started` | 未开始 |
| `in_progress` | 进行中 |
| `completed` | 已完成 |
| `paused` | 已暂停 |
| `skipped` | 已跳过 |

`progress` 必须是 0 到 100 的整数，且必须与状态一致：`not_started=0`、`in_progress=1..99`、`completed=100`；`paused` 和 `skipped` 可保留任意有效进度。Markdown 导入只导入节点；学习时长请使用 JSON 完整备份恢复。

## 何时使用 CSV 或 JSON

| 目的 | 格式与策略 |
| --- | --- |
| 新增一批学习主题 | Markdown，选择“仅新增” |
| 使用 Numbers/Excel 批量修改已有节点 | CSV，选择“按稳定 ID 更新并新增” |
| 将整套数据迁移到另一台电脑 | JSON，选择“完整恢复” |

CSV 必须保留完整表头：`id,parent_id,path,title,status,own_progress,progress_mode,note,sort_order`。`id` 和 `parent_id` 是稳定引用，不能用标题替代。JSON 只允许“完整恢复”，会覆盖现有全部节点、学习记录和设置；只应使用由 ReviewTree 导出的可信备份。

## 数据安全约定

- Markdown 和普通 CSV 不会根据同名标题自动合并。
- 所有批量导入必须先预览、再确认。
- 导入、恢复和删除都会创建保护备份；备份目录显示在应用底部。
- 遇到循环父子关系、孤儿节点、未来 JSON 版本或格式错误时，应停止导入并修正源数据，不要绕过校验。
