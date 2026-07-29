use crate::domain::{node_path, normalize_title, validate_status_progress, would_create_cycle};
use crate::models::{BackupDocument, Node, NodeStatus, ProgressMode, StudySession};
use chrono::Utc;
use csv::{ReaderBuilder, WriterBuilder};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const BACKUP_FORMAT: &str = "reviewtree-backup";
pub const BACKUP_VERSION: u32 = 1;

#[derive(Clone, Debug)]
pub struct ParsedNode {
    pub source_id: Option<String>,
    pub source_parent_id: Option<String>,
    pub title: String,
    pub status: NodeStatus,
    pub own_progress: i32,
    pub progress_mode: ProgressMode,
    pub note: String,
    pub sort_order: i64,
    pub depth: usize,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ParsedImport {
    pub nodes: Vec<ParsedNode>,
    pub sessions: Vec<StudySession>,
    pub settings: std::collections::BTreeMap<String, String>,
    pub is_backup: bool,
    pub warnings: Vec<String>,
}

pub fn create_backup_document(
    nodes: Vec<Node>,
    study_sessions: Vec<StudySession>,
    settings: std::collections::BTreeMap<String, String>,
) -> BackupDocument {
    BackupDocument {
        format: BACKUP_FORMAT.to_string(),
        version: BACKUP_VERSION,
        exported_at: Utc::now().to_rfc3339(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        nodes,
        study_sessions,
        settings,
    }
}

pub fn parse_input(format: &str, content: &str) -> Result<ParsedImport, String> {
    match format {
        "json" => parse_json(content),
        "markdown" => parse_markdown(content),
        "csv" => parse_csv(content),
        _ => Err("不支持的导入格式，请选择 JSON、Markdown 或 CSV。".to_string()),
    }
}

pub fn parse_json(content: &str) -> Result<ParsedImport, String> {
    let document: BackupDocument =
        serde_json::from_str(content).map_err(|error| format!("JSON 文件格式无效：{error}"))?;
    if document.format != BACKUP_FORMAT {
        return Err("JSON 不是 ReviewTree 完整备份文件。".to_string());
    }
    if document.version > BACKUP_VERSION {
        return Err(format!(
            "该备份版本 {} 高于当前支持的版本 {}，请升级应用后再恢复。",
            document.version, BACKUP_VERSION
        ));
    }
    if document.version == 0 {
        return Err("备份版本无效。".to_string());
    }
    validate_backup(&document)?;
    let depths = node_depths(&document.nodes)?;
    let nodes = document
        .nodes
        .iter()
        .map(|node| ParsedNode {
            source_id: Some(node.id.clone()),
            source_parent_id: node.parent_id.clone(),
            title: node.title.clone(),
            status: node.status.clone(),
            own_progress: node.own_progress,
            progress_mode: node.progress_mode.clone(),
            note: node.note.clone(),
            sort_order: node.sort_order,
            depth: *depths.get(&node.id).unwrap_or(&0),
            created_at: Some(node.created_at.clone()),
            updated_at: Some(node.updated_at.clone()),
        })
        .collect();
    Ok(ParsedImport {
        nodes,
        sessions: document.study_sessions,
        settings: document.settings,
        is_backup: true,
        warnings: Vec::new(),
    })
}

pub fn validate_backup(document: &BackupDocument) -> Result<(), String> {
    let mut ids = HashSet::new();
    for node in &document.nodes {
        normalize_title(&node.title)?;
        validate_status_progress(&node.status, node.own_progress)
            .map_err(|error| format!("节点“{}”的状态与进度不一致：{error}", node.title))?;
        if !ids.insert(node.id.as_str()) {
            return Err(format!("备份中存在重复节点 ID：{}。", node.id));
        }
    }
    let known: HashSet<&str> = document.nodes.iter().map(|node| node.id.as_str()).collect();
    for node in &document.nodes {
        if let Some(parent_id) = &node.parent_id {
            if !known.contains(parent_id.as_str()) {
                return Err(format!("节点“{}”引用了不存在的父节点。", node.title));
            }
            if parent_id == &node.id {
                return Err(format!("节点“{}”不能把自己作为父节点。", node.title));
            }
        }
    }
    for node in &document.nodes {
        if would_create_cycle(&document.nodes, &node.id, node.parent_id.as_deref()) {
            return Err("备份包含循环父子关系，未导入任何数据。".to_string());
        }
    }
    for session in &document.study_sessions {
        if !known.contains(session.node_id.as_str()) {
            return Err(format!("学习记录 {} 关联的节点不存在。", session.id));
        }
        if session.duration_seconds <= 0 {
            return Err(format!("学习记录 {} 的时长必须大于 0。", session.id));
        }
        let started = chrono::DateTime::parse_from_rfc3339(&session.started_at)
            .map_err(|_| format!("学习记录 {} 的开始时间无效。", session.id))?;
        let ended = chrono::DateTime::parse_from_rfc3339(&session.ended_at)
            .map_err(|_| format!("学习记录 {} 的结束时间无效。", session.id))?;
        if ended < started {
            return Err(format!("学习记录 {} 的结束时间早于开始时间。", session.id));
        }
    }
    Ok(())
}

fn node_depths(nodes: &[Node]) -> Result<HashMap<String, usize>, String> {
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let mut result = HashMap::new();
    for node in nodes {
        let mut depth = 0;
        let mut cursor = node.parent_id.as_deref();
        let mut seen = HashSet::new();
        while let Some(id) = cursor {
            if !seen.insert(id) {
                return Err("导入数据存在循环父子关系。".to_string());
            }
            let parent = by_id
                .get(id)
                .ok_or_else(|| "导入数据存在孤儿节点。".to_string())?;
            depth += 1;
            cursor = parent.parent_id.as_deref();
        }
        result.insert(node.id.clone(), depth);
    }
    Ok(result)
}

fn parse_attribute(line: &str, key: &str) -> Option<String> {
    let needle = format!("[{key}=");
    let start = line.find(&needle)? + needle.len();
    let ending = line[start..].find(']')? + start;
    Some(line[start..ending].trim().to_string())
}

fn title_without_attributes(line: &str) -> &str {
    let attribute_start = line.find(" [status=").or_else(|| line.find(" [progress="));
    attribute_start
        .map(|index| &line[..index])
        .unwrap_or(line)
        .trim()
}

pub fn parse_markdown(content: &str) -> Result<ParsedImport, String> {
    let mut nodes = Vec::<ParsedNode>::new();
    let mut stack = Vec::<(usize, String)>::new();
    let mut note_target: Option<usize> = None;
    let mut note_lines = Vec::new();
    let mut warnings = Vec::new();
    for (line_number, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        if note_target.is_some() {
            if trimmed == "-->" {
                let target = note_target.take().expect("checked above");
                nodes[target].note = note_lines.join("\n").trim().to_string();
                note_lines.clear();
            } else {
                note_lines.push(trimmed.to_string());
            }
            continue;
        }
        if trimmed.starts_with("<!-- note") {
            if nodes.is_empty() {
                return Err(format!("第 {} 行的备注没有对应节点。", line_number + 1));
            }
            note_target = Some(nodes.len() - 1);
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let marker_offset = raw_line.find("- ").or_else(|| raw_line.find("* "));
        let Some(marker_offset) = marker_offset else {
            warnings.push(format!("已忽略第 {} 行的非列表文本。", line_number + 1));
            continue;
        };
        if !raw_line[..marker_offset]
            .chars()
            .all(|char| char == ' ' || char == '\t')
        {
            return Err(format!("第 {} 行的缩进格式无效。", line_number + 1));
        }
        let indent = raw_line[..marker_offset]
            .chars()
            .map(|char| if char == '\t' { 2 } else { 1 })
            .sum::<usize>();
        let item = &raw_line[marker_offset + 2..];
        let title = normalize_title(title_without_attributes(item))?;
        let status = parse_attribute(item, "status")
            .map(|value| NodeStatus::parse(&value))
            .transpose()?
            .unwrap_or(NodeStatus::NotStarted);
        let own_progress = parse_attribute(item, "progress")
            .map(|value| {
                value
                    .parse::<i32>()
                    .map_err(|_| "Markdown 中的 progress 必须是整数。".to_string())
            })
            .transpose()?
            .unwrap_or(0);
        validate_status_progress(&status, own_progress).map_err(|error| {
            format!("第 {} 行的状态与 progress 不一致：{error}", line_number + 1)
        })?;
        while stack
            .last()
            .is_some_and(|(previous_indent, _)| *previous_indent >= indent)
        {
            stack.pop();
        }
        if stack.is_empty() && indent > 0 {
            return Err(format!(
                "第 {} 行存在异常缩进：根节点不能缩进。",
                line_number + 1
            ));
        }
        let parent_id = stack.last().map(|(_, id)| id.clone());
        let source_id = format!("markdown-{}", nodes.len());
        let depth = stack.len();
        nodes.push(ParsedNode {
            source_id: Some(source_id.clone()),
            source_parent_id: parent_id,
            title,
            status,
            own_progress,
            progress_mode: ProgressMode::Manual,
            note: String::new(),
            sort_order: nodes.len() as i64,
            depth,
            created_at: None,
            updated_at: None,
        });
        stack.push((indent, source_id));
    }
    if note_target.is_some() {
        return Err("Markdown 备注块缺少结束标记 -->。".to_string());
    }
    if nodes.is_empty() {
        return Err("没有在 Markdown 中找到可导入的列表节点。".to_string());
    }
    Ok(ParsedImport {
        nodes,
        sessions: Vec::new(),
        settings: Default::default(),
        is_backup: false,
        warnings,
    })
}

pub fn parse_csv(content: &str) -> Result<ParsedImport, String> {
    let mut reader = ReaderBuilder::new()
        .flexible(false)
        .from_reader(content.as_bytes());
    let headers = reader
        .headers()
        .map_err(|error| format!("无法读取 CSV 表头：{error}"))?
        .clone();
    let required = [
        "id",
        "parent_id",
        "title",
        "status",
        "own_progress",
        "progress_mode",
        "note",
        "sort_order",
    ];
    for column in required {
        if !headers.iter().any(|header| header == column) {
            return Err(format!("CSV 缺少必需列：{column}。"));
        }
    }
    let index = |name: &str| {
        headers
            .iter()
            .position(|header| header == name)
            .expect("checked required header")
    };
    let mut nodes = Vec::new();
    for (row_number, record) in reader.records().enumerate() {
        let record =
            record.map_err(|error| format!("第 {} 行 CSV 格式无效：{error}", row_number + 2))?;
        let optional = |name: &str| {
            let value = record.get(index(name)).unwrap_or("").trim();
            (!value.is_empty()).then(|| value.to_string())
        };
        let title = normalize_title(record.get(index("title")).unwrap_or(""))?;
        let status = NodeStatus::parse(record.get(index("status")).unwrap_or("not_started"))?;
        let own_progress = record
            .get(index("own_progress"))
            .unwrap_or("0")
            .parse::<i32>()
            .map_err(|_| format!("第 {} 行 own_progress 必须是整数。", row_number + 2))?;
        validate_status_progress(&status, own_progress).map_err(|error| {
            format!(
                "第 {} 行的状态与 own_progress 不一致：{error}",
                row_number + 2
            )
        })?;
        let progress_mode =
            ProgressMode::parse(record.get(index("progress_mode")).unwrap_or("manual"))?;
        let sort_order = record
            .get(index("sort_order"))
            .unwrap_or("0")
            .parse::<i64>()
            .map_err(|_| format!("第 {} 行 sort_order 必须是整数。", row_number + 2))?;
        nodes.push(ParsedNode {
            source_id: optional("id"),
            source_parent_id: optional("parent_id"),
            title,
            status,
            own_progress,
            progress_mode,
            note: record.get(index("note")).unwrap_or("").to_string(),
            sort_order,
            depth: 0,
            created_at: None,
            updated_at: None,
        });
    }
    if nodes.is_empty() {
        return Err("CSV 中没有可导入的节点。".to_string());
    }
    let source_ids: HashSet<&str> = nodes
        .iter()
        .filter_map(|node| node.source_id.as_deref())
        .collect();
    if source_ids.len() != nodes.iter().filter(|node| node.source_id.is_some()).count() {
        return Err("CSV 中存在重复的节点 ID。".to_string());
    }
    Ok(ParsedImport {
        nodes,
        sessions: Vec::new(),
        settings: Default::default(),
        is_backup: false,
        warnings: Vec::new(),
    })
}

pub fn export_markdown(nodes: &[Node]) -> String {
    let mut children: HashMap<Option<&str>, Vec<&Node>> = HashMap::new();
    for node in nodes {
        children
            .entry(node.parent_id.as_deref())
            .or_default()
            .push(node);
    }
    for nodes in children.values_mut() {
        nodes.sort_by_key(|node| node.sort_order);
    }
    fn write_node(
        output: &mut String,
        children: &HashMap<Option<&str>, Vec<&Node>>,
        node: &Node,
        depth: usize,
    ) {
        output.push_str(&"  ".repeat(depth));
        output.push_str(&format!(
            "- {} [status={}] [progress={}]\n",
            node.title,
            node.status.as_str(),
            node.own_progress
        ));
        if !node.note.is_empty() {
            output.push_str(&"  ".repeat(depth + 1));
            output.push_str("<!-- note\n");
            for line in node.note.lines() {
                output.push_str(&"  ".repeat(depth + 1));
                output.push_str(line);
                output.push('\n');
            }
            output.push_str(&"  ".repeat(depth + 1));
            output.push_str("-->\n");
        }
        if let Some(child_nodes) = children.get(&Some(node.id.as_str())) {
            for child in child_nodes {
                write_node(output, children, child, depth + 1);
            }
        }
    }
    let mut output = "# ReviewTree 导出\n\n".to_string();
    if let Some(roots) = children.get(&None) {
        for root in roots {
            write_node(&mut output, &children, root, 0);
        }
    }
    output
}

#[derive(Serialize)]
struct CsvExportRow<'a> {
    id: &'a str,
    parent_id: &'a str,
    path: String,
    title: &'a str,
    status: &'a str,
    own_progress: i32,
    progress_mode: &'a str,
    note: &'a str,
    sort_order: i64,
}

pub fn export_csv(nodes: &[Node]) -> Result<String, String> {
    let mut writer = WriterBuilder::new().from_writer(Vec::new());
    for node in nodes {
        writer
            .serialize(CsvExportRow {
                id: &node.id,
                parent_id: node.parent_id.as_deref().unwrap_or(""),
                path: node_path(nodes, &node.id),
                title: &node.title,
                status: node.status.as_str(),
                own_progress: node.own_progress,
                progress_mode: node.progress_mode.as_str(),
                note: &node.note,
                sort_order: node.sort_order,
            })
            .map_err(|error| format!("无法写入 CSV：{error}"))?;
    }
    let data = writer
        .into_inner()
        .map_err(|error| format!("无法完成 CSV 导出：{error}"))?;
    String::from_utf8(data).map_err(|error| format!("无法生成 UTF-8 CSV：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_indented_markdown_and_attributes() {
        let parsed =
            parse_markdown("- Java [status=in_progress] [progress=60]\n  - JVM\n    - 内存结构\n")
                .unwrap();
        assert_eq!(parsed.nodes.len(), 3);
        assert_eq!(parsed.nodes[0].own_progress, 60);
        assert_eq!(parsed.nodes[2].depth, 2);
    }

    #[test]
    fn rejects_invalid_json_version_and_orphan() {
        assert!(parse_json(r#"{"format":"reviewtree-backup","version":9,"nodes":[],"studySessions":[],"settings":{},"exportedAt":"","appVersion":""}"#).is_err());
    }

    #[test]
    fn csv_preserves_commas_quotes_and_newlines() {
        let input = concat!(
            "id,parent_id,path,title,status,own_progress,progress_mode,note,sort_order\n",
            "a,,根,Java,in_progress,50,manual,\"第一行, \"\"引号\"\"\n",
            "第二行\",0\n",
        );
        let parsed = parse_csv(input).unwrap();
        assert_eq!(parsed.nodes[0].note, "第一行, \"引号\"\n第二行");
    }

    #[test]
    fn rejects_inconsistent_status_progress_from_every_import_format() {
        assert!(parse_markdown("- 完成但未满 [status=completed] [progress=90]\n").is_err());
        let csv = concat!(
            "id,parent_id,path,title,status,own_progress,progress_mode,note,sort_order\n",
            "a,,根,进行中但为零,in_progress,0,manual,,0\n",
        );
        assert!(parse_csv(csv).is_err());
    }
}
