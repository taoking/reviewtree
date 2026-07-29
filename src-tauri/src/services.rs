use crate::db;
use crate::domain::{apply_status_progress, node_path, normalize_title, would_create_cycle};
use crate::import_export::{self, create_backup_document, ParsedImport};
use crate::models::*;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, types::Type, Connection, OptionalExtension, Row, Transaction};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub database_path: PathBuf,
    pub backup_path: PathBuf,
    pub log_path: PathBuf,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn node_from_row(row: &Row<'_>) -> rusqlite::Result<Node> {
    let status: String = row.get(3)?;
    let progress_mode: String = row.get(5)?;
    let decode_error = |value: String| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            Type::Text,
            Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, value)),
        )
    };
    Ok(Node {
        id: row.get(0)?, parent_id: row.get(1)?, title: row.get(2)?,
        status: NodeStatus::parse(&status).map_err(decode_error)?, own_progress: row.get(4)?,
        progress_mode: ProgressMode::parse(&progress_mode).map_err(decode_error)?, note: row.get(6)?,
        sort_order: row.get(7)?, created_at: row.get(8)?, updated_at: row.get(9)?,
    })
}

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<StudySession> {
    Ok(StudySession {
        id: row.get(0)?, node_id: row.get(1)?, started_at: row.get(2)?, ended_at: row.get(3)?,
        duration_seconds: row.get(4)?, note: row.get(5)?, created_at: row.get(6)?, updated_at: row.get(7)?,
    })
}

fn active_timer_from_row(row: &Row<'_>) -> rusqlite::Result<ActiveTimer> {
    Ok(ActiveTimer {
        node_id: row.get(0)?, started_at: row.get(1)?, accumulated_seconds: row.get(2)?,
        state: row.get(3)?, updated_at: row.get(4)?,
    })
}

pub fn app_info(state: &AppState) -> AppInfo {
    AppInfo {
        database_path: state.database_path.display().to_string(),
        backup_path: state.backup_path.display().to_string(),
        log_path: state.log_path.display().to_string(),
    }
}

pub fn load_nodes_raw(state: &AppState) -> Result<Vec<Node>, String> {
    let connection = db::open(&state.database_path)?;
    let mut statement = connection
        .prepare("SELECT id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at FROM nodes ORDER BY parent_id IS NOT NULL, parent_id, sort_order, created_at")
        .map_err(|error| format!("无法读取节点：{error}"))?;
    let rows = statement.query_map([], node_from_row).map_err(|error| format!("无法查询节点：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| format!("无法解析节点数据：{error}"))
}

fn load_sessions_raw(state: &AppState) -> Result<Vec<StudySession>, String> {
    let connection = db::open(&state.database_path)?;
    let mut statement = connection
        .prepare("SELECT id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at FROM study_sessions ORDER BY started_at DESC")
        .map_err(|error| format!("无法读取学习记录：{error}"))?;
    let rows = statement.query_map([], session_from_row).map_err(|error| format!("无法查询学习记录：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| format!("无法解析学习记录：{error}"))
}

fn load_settings(state: &AppState) -> Result<BTreeMap<String, String>, String> {
    let connection = db::open(&state.database_path)?;
    let mut statement = connection.prepare("SELECT key, value FROM app_settings")
        .map_err(|error| format!("无法读取应用设置：{error}"))?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|error| format!("无法查询应用设置：{error}"))?;
    rows.collect::<Result<BTreeMap<_, _>, _>>().map_err(|error| format!("无法解析应用设置：{error}"))
}

pub fn load_active_timer(state: &AppState) -> Result<Option<ActiveTimer>, String> {
    let connection = db::open(&state.database_path)?;
    connection.query_row(
        "SELECT node_id, started_at, accumulated_seconds, state, updated_at FROM active_timer WHERE id = 1",
        [], active_timer_from_row,
    ).optional().map_err(|error| format!("无法读取活动计时器：{error}"))
}

fn direct_seconds_by_node(connection: &Connection) -> Result<HashMap<String, i64>, String> {
    let mut statement = connection.prepare("SELECT node_id, COALESCE(SUM(duration_seconds), 0) FROM study_sessions GROUP BY node_id")
        .map_err(|error| format!("无法统计学习时长：{error}"))?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
        .map_err(|error| format!("无法统计学习时长：{error}"))?;
    rows.collect::<Result<HashMap<_, _>, _>>().map_err(|error| format!("无法解析时长统计：{error}"))
}

fn total_for(
    id: &str,
    children: &HashMap<Option<String>, Vec<String>>,
    direct: &HashMap<String, i64>,
    memo: &mut HashMap<String, i64>,
) -> i64 {
    if let Some(total) = memo.get(id) {
        return *total;
    }
    let children_total = children.get(&Some(id.to_string())).map(|ids| {
        ids.iter().map(|child| total_for(child, children, direct, memo)).sum::<i64>()
    }).unwrap_or(0);
    let total = direct.get(id).copied().unwrap_or(0) + children_total;
    memo.insert(id.to_string(), total);
    total
}

fn displayed_progress_for(
    id: &str,
    by_id: &HashMap<&str, &Node>,
    children: &HashMap<Option<String>, Vec<String>>,
    memo: &mut HashMap<String, i32>,
) -> i32 {
    if let Some(progress) = memo.get(id) { return *progress; }
    let node = by_id[id];
    if node.progress_mode == ProgressMode::Manual {
        memo.insert(id.to_string(), node.own_progress);
        return node.own_progress;
    }
    let direct = children.get(&Some(id.to_string())).cloned().unwrap_or_default();
    let included: Vec<String> = direct.into_iter().filter(|child_id| by_id[child_id.as_str()].status != NodeStatus::Skipped).collect();
    let progress = if included.is_empty() { node.own_progress } else {
        (included.iter().map(|child_id| displayed_progress_for(child_id, by_id, children, memo)).sum::<i32>() as f64 / included.len() as f64).round() as i32
    };
    memo.insert(id.to_string(), progress);
    progress
}

pub fn load_node_stats(state: &AppState) -> Result<Vec<NodeWithStats>, String> {
    let nodes = load_nodes_raw(state)?;
    let connection = db::open(&state.database_path)?;
    let direct = direct_seconds_by_node(&connection)?;
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let mut children: HashMap<Option<String>, Vec<String>> = HashMap::new();
    for node in &nodes {
        children.entry(node.parent_id.clone()).or_default().push(node.id.clone());
    }
    let mut totals = HashMap::new();
    let mut calculated = HashMap::new();
    let mut result = Vec::with_capacity(nodes.len());
    for node in &nodes {
        result.push(NodeWithStats {
            node: node.clone(), direct_seconds: direct.get(&node.id).copied().unwrap_or(0),
            total_seconds: total_for(&node.id, &children, &direct, &mut totals),
            calculated_progress: displayed_progress_for(&node.id, &by_id, &children, &mut calculated),
        });
    }
    Ok(result)
}

pub fn bootstrap(state: &AppState) -> Result<BootstrapData, String> {
    Ok(BootstrapData {
        nodes: load_node_stats(state)?, sessions: load_sessions_raw(state)?, active_timer: load_active_timer(state)?, app_info: app_info(state),
    })
}

fn parent_exists(connection: &Connection, parent_id: &str) -> Result<bool, String> {
    connection.query_row("SELECT 1 FROM nodes WHERE id = ?1", [parent_id], |_| Ok(())).optional()
        .map(|result| result.is_some()).map_err(|error| format!("无法校验父节点：{error}"))
}

fn get_node(connection: &Connection, id: &str) -> Result<Node, String> {
    connection.query_row(
        "SELECT id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at FROM nodes WHERE id = ?1",
        [id], node_from_row,
    ).optional().map_err(|error| format!("无法读取节点：{error}"))?
        .ok_or_else(|| "找不到该节点，它可能已被删除。".to_string())
}

fn next_sort_order(connection: &Connection, parent_id: Option<&str>) -> Result<i64, String> {
    connection.query_row(
        "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM nodes WHERE parent_id IS ?1",
        [parent_id], |row| row.get(0),
    ).map_err(|error| format!("无法计算节点排序：{error}"))
}

pub fn create_node(state: &AppState, input: CreateNodeInput) -> Result<Node, String> {
    let title = normalize_title(&input.title)?;
    let mut connection = db::open(&state.database_path)?;
    if let Some(parent_id) = &input.parent_id {
        if !parent_exists(&connection, parent_id)? {
            return Err("选择的父节点不存在，无法创建子节点。".to_string());
        }
    }
    let transaction = connection.transaction().map_err(|error| format!("无法开始创建节点事务：{error}"))?;
    let id = Uuid::new_v4().to_string();
    let timestamp = now();
    let sort_order = next_sort_order(&transaction, input.parent_id.as_deref())?;
    let progress_mode = if input.parent_id.is_some() { ProgressMode::Manual } else { ProgressMode::Manual };
    transaction.execute(
        "INSERT INTO nodes (id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, 'not_started', 0, ?4, '', ?5, ?6, ?6)",
        params![id, input.parent_id, title, progress_mode.as_str(), sort_order, timestamp],
    ).map_err(|error| format!("无法创建节点：{error}"))?;
    if let Some(parent_id) = &input.parent_id {
        transaction.execute(
            "UPDATE nodes SET progress_mode = CASE WHEN progress_mode = 'manual' THEN 'children' ELSE progress_mode END, updated_at = ?2 WHERE id = ?1",
            params![parent_id, now()],
        ).map_err(|error| format!("无法更新父节点进度模式：{error}"))?;
    }
    transaction.commit().map_err(|error| format!("无法提交新节点：{error}"))?;
    Ok(Node { id, parent_id: input.parent_id, title, status: NodeStatus::NotStarted, own_progress: 0, progress_mode, note: String::new(), sort_order, created_at: timestamp.clone(), updated_at: timestamp })
}

pub fn update_node(state: &AppState, input: UpdateNodeInput) -> Result<Node, String> {
    let connection = db::open(&state.database_path)?;
    let current = get_node(&connection, &input.id)?;
    let title = match input.title { Some(value) => normalize_title(&value)?, None => current.title.clone() };
    let (status, own_progress) = apply_status_progress(current.status.clone(), current.own_progress, input.status, input.own_progress)?;
    let progress_mode = input.progress_mode.unwrap_or(current.progress_mode.clone());
    let note = input.note.unwrap_or(current.note.clone());
    let updated_at = now();
    connection.execute(
        "UPDATE nodes SET title = ?2, status = ?3, own_progress = ?4, progress_mode = ?5, note = ?6, updated_at = ?7 WHERE id = ?1",
        params![current.id, title, status.as_str(), own_progress, progress_mode.as_str(), note, updated_at],
    ).map_err(|error| format!("保存节点失败：{error}"))?;
    Ok(Node { title, status, own_progress, progress_mode, note, updated_at, ..current })
}

fn normalize_siblings(transaction: &Transaction<'_>, parent_id: Option<&str>, ordered_ids: &[String]) -> Result<(), String> {
    for (index, id) in ordered_ids.iter().enumerate() {
        transaction.execute("UPDATE nodes SET parent_id = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?1", params![id, parent_id, index as i64, now()])
            .map_err(|error| format!("无法保存节点排序：{error}"))?;
    }
    Ok(())
}

fn sibling_ids(connection: &Connection, parent_id: Option<&str>) -> Result<Vec<String>, String> {
    let mut statement = connection.prepare("SELECT id FROM nodes WHERE parent_id IS ?1 ORDER BY sort_order, created_at")
        .map_err(|error| format!("无法读取同级节点：{error}"))?;
    let rows = statement.query_map([parent_id], |row| row.get(0)).map_err(|error| format!("无法查询同级节点：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| format!("无法解析同级节点：{error}"))
}

pub fn move_node(state: &AppState, input: MoveNodeInput) -> Result<(), String> {
    let mut connection = db::open(&state.database_path)?;
    let current = get_node(&connection, &input.id)?;
    if let Some(parent_id) = &input.parent_id {
        if !parent_exists(&connection, parent_id)? { return Err("目标父节点不存在。".to_string()); }
    }
    let nodes = load_nodes_raw(state)?;
    if would_create_cycle(&nodes, &input.id, input.parent_id.as_deref()) {
        return Err("不能将节点移动到自身或其后代节点下。".to_string());
    }
    let transaction = connection.transaction().map_err(|error| format!("无法开始移动节点事务：{error}"))?;
    let mut target = sibling_ids(&transaction, input.parent_id.as_deref())?;
    target.retain(|id| id != &input.id);
    let insertion = input.index.min(target.len());
    target.insert(insertion, input.id.clone());
    if current.parent_id != input.parent_id {
        let old: Vec<String> = sibling_ids(&transaction, current.parent_id.as_deref())?.into_iter().filter(|id| id != &input.id).collect();
        normalize_siblings(&transaction, current.parent_id.as_deref(), &old)?;
    }
    normalize_siblings(&transaction, input.parent_id.as_deref(), &target)?;
    transaction.commit().map_err(|error| format!("无法提交节点移动：{error}"))
}

pub fn delete_summary(state: &AppState, id: &str) -> Result<(usize, usize, i64), String> {
    let nodes = load_nodes_raw(state)?;
    if !nodes.iter().any(|node| node.id == id) { return Err("找不到要删除的节点。".to_string()); }
    let mut descendant_ids = HashSet::from([id.to_string()]);
    let mut changed = true;
    while changed {
        changed = false;
        for node in &nodes {
            if node.parent_id.as_ref().is_some_and(|parent| descendant_ids.contains(parent)) && descendant_ids.insert(node.id.clone()) { changed = true; }
        }
    }
    let connection = db::open(&state.database_path)?;
    let mut sessions = 0usize;
    let mut duration = 0i64;
    for descendant_id in &descendant_ids {
        let (count, seconds): (i64, i64) = connection.query_row("SELECT COUNT(*), COALESCE(SUM(duration_seconds), 0) FROM study_sessions WHERE node_id = ?1", [descendant_id], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|error| format!("无法统计删除影响：{error}"))?;
        sessions += count as usize; duration += seconds;
    }
    Ok((descendant_ids.len(), sessions, duration))
}

pub fn delete_node(state: &AppState, id: &str) -> Result<String, String> {
    let connection = db::open(&state.database_path)?;
    let active: Option<String> = connection.query_row("SELECT node_id FROM active_timer WHERE id = 1", [], |row| row.get(0)).optional()
        .map_err(|error| format!("无法检查活动计时器：{error}"))?;
    if active.as_deref() == Some(id) {
        return Err("该节点正在计时，请先停止或放弃计时器后再删除。".to_string());
    }
    let backup_path = create_protection_backup(state, "before-delete")?;
    connection.execute("DELETE FROM nodes WHERE id = ?1", [id]).map_err(|error| format!("删除节点失败：{error}"))?;
    Ok(backup_path)
}

pub fn search_nodes(state: &AppState, query: &str) -> Result<Vec<SearchResult>, String> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() { return Ok(Vec::new()); }
    let raw = load_nodes_raw(state)?;
    let stats = load_node_stats(state)?;
    let stats_by_id: HashMap<String, NodeWithStats> = stats.into_iter().map(|node| (node.node.id.clone(), node)).collect();
    Ok(raw.iter().filter(|node| node.title.to_lowercase().contains(&trimmed) || node.note.to_lowercase().contains(&trimmed))
        .filter_map(|node| stats_by_id.get(&node.id).cloned().map(|with_stats| SearchResult { node: with_stats, path: node_path(&raw, &node.id) })).collect())
}

pub fn start_timer(state: &AppState, node_id: &str) -> Result<ActiveTimer, String> {
    let connection = db::open(&state.database_path)?;
    get_node(&connection, node_id)?;
    if let Some(existing) = load_active_timer(state)? {
        return Err(format!("当前正在为“{}”计时，请先停止该计时器。", existing.node_id));
    }
    let timer = ActiveTimer { node_id: node_id.to_string(), started_at: now(), accumulated_seconds: 0, state: "running".to_string(), updated_at: now() };
    connection.execute("INSERT INTO active_timer(id, node_id, started_at, accumulated_seconds, state, updated_at) VALUES (1, ?1, ?2, 0, 'running', ?3)", params![timer.node_id, timer.started_at, timer.updated_at])
        .map_err(|error| format!("无法开始计时：{error}"))?;
    Ok(timer)
}

pub fn stop_timer(state: &AppState, input: StopTimerInput) -> Result<StudySession, String> {
    let mut connection = db::open(&state.database_path)?;
    let timer = connection.query_row("SELECT node_id, started_at, accumulated_seconds, state, updated_at FROM active_timer WHERE id = 1", [], active_timer_from_row)
        .optional().map_err(|error| format!("无法读取活动计时器：{error}"))?.ok_or_else(|| "当前没有正在运行的计时器。".to_string())?;
    let started = DateTime::parse_from_rfc3339(&timer.started_at).map_err(|_| "活动计时器的开始时间已损坏，请放弃后重新开始。".to_string())?.with_timezone(&Utc);
    let ended = Utc::now();
    let duration_seconds = (ended.signed_duration_since(started).num_seconds() + timer.accumulated_seconds).max(1);
    let timestamp = now();
    let session = StudySession { id: Uuid::new_v4().to_string(), node_id: timer.node_id, started_at: started.to_rfc3339(), ended_at: ended.to_rfc3339(), duration_seconds, note: input.note.trim().to_string(), created_at: timestamp.clone(), updated_at: timestamp };
    let transaction = connection.transaction().map_err(|error| format!("无法开始停止计时事务：{error}"))?;
    insert_session(&transaction, &session)?;
    transaction.execute("DELETE FROM active_timer WHERE id = 1", []).map_err(|error| format!("无法关闭活动计时器：{error}"))?;
    transaction.commit().map_err(|error| format!("无法保存学习记录：{error}"))?;
    Ok(session)
}

pub fn discard_timer(state: &AppState) -> Result<(), String> {
    let connection = db::open(&state.database_path)?;
    connection.execute("DELETE FROM active_timer WHERE id = 1", []).map_err(|error| format!("无法放弃活动计时器：{error}"))?;
    Ok(())
}

fn insert_session(transaction: &Transaction<'_>, session: &StudySession) -> Result<(), String> {
    transaction.execute(
        "INSERT INTO study_sessions(id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![session.id, session.node_id, session.started_at, session.ended_at, session.duration_seconds, session.note, session.created_at, session.updated_at],
    ).map_err(|error| format!("无法写入学习记录：{error}"))?;
    Ok(())
}

pub fn create_manual_session(state: &AppState, input: ManualSessionInput) -> Result<StudySession, String> {
    if input.duration_minutes <= 0 { return Err("补录时长必须大于 0 分钟。".to_string()); }
    let connection = db::open(&state.database_path)?;
    get_node(&connection, &input.node_id)?;
    let ended = input.ended_at.as_deref().map(|value| DateTime::parse_from_rfc3339(value).map(|time| time.with_timezone(&Utc)).map_err(|_| "补录结束时间格式无效。".to_string())).transpose()?.unwrap_or_else(Utc::now);
    let duration_seconds = input.duration_minutes.checked_mul(60).ok_or_else(|| "补录时长过大。".to_string())?;
    let timestamp = now();
    let session = StudySession { id: Uuid::new_v4().to_string(), node_id: input.node_id, started_at: (ended - Duration::seconds(duration_seconds)).to_rfc3339(), ended_at: ended.to_rfc3339(), duration_seconds, note: input.note.trim().to_string(), created_at: timestamp.clone(), updated_at: timestamp };
    let transaction = connection.unchecked_transaction().map_err(|error| format!("无法开始补录事务：{error}"))?;
    insert_session(&transaction, &session)?;
    transaction.commit().map_err(|error| format!("无法保存补录记录：{error}"))?;
    Ok(session)
}

pub fn export_json(state: &AppState) -> Result<String, String> {
    serde_json::to_string_pretty(&create_backup_document(load_nodes_raw(state)?, load_sessions_raw(state)?, load_settings(state)?))
        .map_err(|error| format!("无法生成 JSON 备份：{error}"))
}

pub fn export_markdown(state: &AppState) -> Result<String, String> { Ok(import_export::export_markdown(&load_nodes_raw(state)?)) }
pub fn export_csv(state: &AppState) -> Result<String, String> { import_export::export_csv(&load_nodes_raw(state)?) }

pub fn create_protection_backup(state: &AppState, prefix: &str) -> Result<String, String> {
    fs::create_dir_all(&state.backup_path).map_err(|error| format!("无法创建自动备份目录：{error}"))?;
    let filename = format!("reviewtree-{prefix}-{}.json", Utc::now().format("%Y%m%d-%H%M%S-%3f"));
    let path = state.backup_path.join(filename);
    fs::write(&path, export_json(state)?).map_err(|error| format!("无法写入自动保护备份：{error}"))?;
    Ok(path.display().to_string())
}

pub fn preview_import(state: &AppState, format: &str, content: &str) -> Result<ImportPreview, String> {
    let parsed = import_export::parse_input(format, content)?;
    let existing: HashSet<String> = load_nodes_raw(state)?.into_iter().map(|node| node.id).collect();
    let update_count = parsed.nodes.iter().filter(|node| node.source_id.as_ref().is_some_and(|id| existing.contains(id))).count();
    let max_depth = parsed.nodes.iter().map(|node| node.depth).max().unwrap_or(0);
    Ok(ImportPreview {
        format: format.to_string(), node_count: parsed.nodes.len(), session_count: parsed.sessions.len(), max_depth,
        empty_title_count: 0, update_count, create_count: parsed.nodes.len() - update_count, warnings: parsed.warnings,
    })
}

fn insert_node(transaction: &Transaction<'_>, node: &Node) -> Result<(), String> {
    transaction.execute(
        "INSERT INTO nodes(id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![node.id, node.parent_id, node.title, node.status.as_str(), node.own_progress, node.progress_mode.as_str(), node.note, node.sort_order, node.created_at, node.updated_at],
    ).map_err(|error| format!("无法导入节点“{}”：{error}", node.title))?;
    Ok(())
}

fn restore_backup(state: &AppState, parsed: ParsedImport) -> Result<(usize, usize), String> {
    let mut connection = db::open(&state.database_path)?;
    let transaction = connection.transaction().map_err(|error| format!("无法开始恢复事务：{error}"))?;
    transaction.execute("DELETE FROM active_timer", []).map_err(|error| format!("无法清理活动计时器：{error}"))?;
    transaction.execute("DELETE FROM nodes", []).map_err(|error| format!("无法清理旧节点：{error}"))?;
    let mut inserted = HashSet::new();
    let mut pending = parsed.nodes.clone();
    while !pending.is_empty() {
        let before = pending.len();
        let mut remaining = Vec::new();
        for node in pending {
            if node.source_parent_id.as_deref().is_none_or(|parent| inserted.contains(parent)) {
                let id = node.source_id.clone().ok_or_else(|| "完整备份节点缺少 ID。".to_string())?;
                let created_at = node.created_at.unwrap_or_else(now);
                let updated_at = node.updated_at.unwrap_or_else(now);
                insert_node(&transaction, &Node { id: id.clone(), parent_id: node.source_parent_id, title: node.title, status: node.status, own_progress: node.own_progress, progress_mode: node.progress_mode, note: node.note, sort_order: node.sort_order, created_at, updated_at })?;
                inserted.insert(id);
            } else { remaining.push(node); }
        }
        if remaining.len() == before { return Err("备份父子关系无法恢复，事务已回滚。".to_string()); }
        pending = remaining;
    }
    for session in &parsed.sessions { insert_session(&transaction, session)?; }
    transaction.execute("DELETE FROM app_settings", []).map_err(|error| format!("无法恢复应用设置：{error}"))?;
    for (key, value) in &parsed.settings {
        transaction.execute("INSERT INTO app_settings(key, value, updated_at) VALUES (?1, ?2, ?3)", params![key, value, now()])
            .map_err(|error| format!("无法恢复应用设置：{error}"))?;
    }
    transaction.commit().map_err(|error| format!("无法提交备份恢复：{error}"))?;
    Ok((inserted.len(), parsed.sessions.len()))
}

fn import_nodes(state: &AppState, parsed: ParsedImport, mode: &str, target_parent_id: Option<String>) -> Result<(usize, usize), String> {
    if let Some(parent_id) = &target_parent_id {
        let connection = db::open(&state.database_path)?;
        if !parent_exists(&connection, parent_id)? { return Err("所选导入目标节点已不存在。".to_string()); }
    }
    let existing_nodes = load_nodes_raw(state)?;
    let existing_by_id: HashMap<String, Node> = existing_nodes.iter().cloned().map(|node| (node.id.clone(), node)).collect();
    let import_ids: HashSet<String> = parsed.nodes.iter().filter_map(|node| node.source_id.clone()).collect();
    for node in &parsed.nodes {
        if let Some(parent) = &node.source_parent_id {
            if !import_ids.contains(parent) && !existing_by_id.contains_key(parent) {
                return Err(format!("导入节点“{}”引用了不存在的父节点。", node.title));
            }
        }
    }
    let mut connection = db::open(&state.database_path)?;
    let transaction = connection.transaction().map_err(|error| format!("无法开始批量导入事务：{error}"))?;
    let mut id_map = HashMap::<String, String>::new();
    for node in &parsed.nodes {
        if let Some(source_id) = &node.source_id {
            let target_id = if mode == "upsert" && existing_by_id.contains_key(source_id) { source_id.clone() } else if mode == "upsert" { source_id.clone() } else { Uuid::new_v4().to_string() };
            id_map.insert(source_id.clone(), target_id);
        }
    }
    let mut created = 0usize;
    let mut updated = 0usize;
    let mut inserted = HashSet::new();
    let mut pending = parsed.nodes.clone();
    while !pending.is_empty() {
        let before = pending.len();
        let mut remaining = Vec::new();
        for item in pending {
            let parent_id = match &item.source_parent_id {
                Some(parent) if id_map.contains_key(parent) => Some(id_map[parent].clone()),
                Some(parent) => Some(parent.clone()),
                None => target_parent_id.clone(),
            };
            let ready = item.source_parent_id.as_deref().is_none_or(|parent| !id_map.contains_key(parent) || inserted.contains(parent));
            if !ready { remaining.push(item); continue; }
            let id = item.source_id.as_ref().and_then(|source| id_map.get(source)).cloned().unwrap_or_else(|| Uuid::new_v4().to_string());
            let timestamp = now();
            let node = Node { id: id.clone(), parent_id, title: item.title, status: item.status, own_progress: item.own_progress, progress_mode: item.progress_mode, note: item.note, sort_order: item.sort_order, created_at: timestamp.clone(), updated_at: timestamp };
            if mode == "upsert" && existing_by_id.contains_key(&id) {
                let candidate = existing_nodes.clone();
                if would_create_cycle(&candidate, &id, node.parent_id.as_deref()) { return Err("导入会造成节点循环关系，事务已回滚。".to_string()); }
                transaction.execute("UPDATE nodes SET parent_id=?2,title=?3,status=?4,own_progress=?5,progress_mode=?6,note=?7,sort_order=?8,updated_at=?9 WHERE id=?1", params![node.id, node.parent_id, node.title, node.status.as_str(), node.own_progress, node.progress_mode.as_str(), node.note, node.sort_order, node.updated_at])
                    .map_err(|error| format!("无法更新导入节点：{error}"))?;
                updated += 1;
            } else { insert_node(&transaction, &node)?; created += 1; }
            if let Some(source_id) = item.source_id { inserted.insert(source_id); }
        }
        if remaining.len() == before { return Err("导入层级无法解析，事务已回滚。".to_string()); }
        pending = remaining;
    }
    transaction.commit().map_err(|error| format!("无法提交批量导入：{error}"))?;
    Ok((created, updated))
}

pub fn run_import(state: &AppState, input: ImportRequest) -> Result<ImportResult, String> {
    let parsed = import_export::parse_input(&input.format, &input.content)?;
    if input.mode == "replace" {
        if input.format != "json" || !parsed.is_backup { return Err("完整替换仅支持经过校验的 JSON 完整备份。".to_string()); }
    } else if input.mode != "append" && input.mode != "upsert" {
        return Err("不支持的导入策略。".to_string());
    }
    let backup_path = create_protection_backup(state, "before-import")?;
    let (created, updated) = if input.mode == "replace" { restore_backup(state, parsed)? } else { import_nodes(state, parsed, &input.mode, input.target_parent_id)? };
    Ok(ImportResult { created, updated, backup_path })
}

pub fn write_export_file(path: &str, content: &str) -> Result<(), String> {
    let target = PathBuf::from(path);
    if target.exists() { return Err("导出目标已存在，请换一个文件名以避免覆盖。".to_string()); }
    let parent = target.parent().ok_or_else(|| "导出路径无效。".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("无法创建导出目录：{error}"))?;
    fs::write(target, content).map_err(|error| format!("无法写入导出文件：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temporary_state() -> AppState {
        let root = std::env::temp_dir().join(format!("reviewtree-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let state = AppState { database_path: root.join("test.sqlite3"), backup_path: root.join("backups"), log_path: root.join("logs") };
        db::migrate(&state.database_path).unwrap();
        state
    }

    #[test]
    fn repository_crud_move_and_time_aggregation() {
        let state = temporary_state();
        let root = create_node(&state, CreateNodeInput { parent_id: None, title: "Java".into() }).unwrap();
        let child = create_node(&state, CreateNodeInput { parent_id: Some(root.id.clone()), title: "JVM".into() }).unwrap();
        create_manual_session(&state, ManualSessionInput { node_id: child.id.clone(), duration_minutes: 45, ended_at: None, note: String::new() }).unwrap();
        let stats = load_node_stats(&state).unwrap();
        assert_eq!(stats.iter().find(|item| item.node.id == root.id).unwrap().total_seconds, 2700);
        assert!(move_node(&state, MoveNodeInput { id: root.id, parent_id: Some(child.id), index: 0 }).is_err());
    }

    #[test]
    fn json_restore_round_trip() {
        let state = temporary_state();
        create_node(&state, CreateNodeInput { parent_id: None, title: "PHP".into() }).unwrap();
        let json = export_json(&state).unwrap();
        run_import(&state, ImportRequest { format: "json".into(), content: json, mode: "replace".into(), target_parent_id: None }).unwrap();
        assert_eq!(load_nodes_raw(&state).unwrap().len(), 1);
    }
}
