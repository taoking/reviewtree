use crate::db;
use crate::domain::{apply_status_progress, node_path, normalize_title, would_create_cycle};
use crate::import_export::{self, create_backup_document, ParsedImport};
use crate::models::*;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, types::Type, Connection, OptionalExtension, Row, Transaction};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MAX_ERROR_LOG_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub database_path: PathBuf,
    pub backup_path: PathBuf,
    pub log_path: PathBuf,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

pub fn append_error_log(log_dir: &Path, error: &str) -> Result<(), String> {
    fs::create_dir_all(log_dir).map_err(|cause| format!("无法创建日志目录：{cause}"))?;
    let log_path = log_dir.join("reviewtree.log");
    if fs::metadata(&log_path)
        .map(|metadata| metadata.len() >= MAX_ERROR_LOG_BYTES)
        .unwrap_or(false)
    {
        let archive_path = log_dir.join("reviewtree.log.1");
        if archive_path.exists() {
            fs::remove_file(&archive_path)
                .map_err(|cause| format!("无法清理旧日志归档：{cause}"))?;
        }
        fs::rename(&log_path, &archive_path)
            .map_err(|cause| format!("无法轮转错误日志：{cause}"))?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|cause| format!("无法写入错误日志：{cause}"))?;
    writeln!(
        file,
        "{}\tERROR\t{}",
        now(),
        error.replace(['\n', '\r'], " ")
    )
    .map_err(|cause| format!("无法写入错误日志：{cause}"))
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
        id: row.get(0)?,
        parent_id: row.get(1)?,
        title: row.get(2)?,
        status: NodeStatus::parse(&status).map_err(decode_error)?,
        own_progress: row.get(4)?,
        progress_mode: ProgressMode::parse(&progress_mode).map_err(decode_error)?,
        note: row.get(6)?,
        sort_order: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<StudySession> {
    Ok(StudySession {
        id: row.get(0)?,
        node_id: row.get(1)?,
        started_at: row.get(2)?,
        ended_at: row.get(3)?,
        duration_seconds: row.get(4)?,
        note: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn active_timer_from_row(row: &Row<'_>) -> rusqlite::Result<ActiveTimer> {
    Ok(ActiveTimer {
        node_id: row.get(0)?,
        started_at: row.get(1)?,
        accumulated_seconds: row.get(2)?,
        state: row.get(3)?,
        updated_at: row.get(4)?,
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
    let rows = statement
        .query_map([], node_from_row)
        .map_err(|error| format!("无法查询节点：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("无法解析节点数据：{error}"))
}

fn load_sessions_raw(state: &AppState) -> Result<Vec<StudySession>, String> {
    let connection = db::open(&state.database_path)?;
    let mut statement = connection
        .prepare("SELECT id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at FROM study_sessions ORDER BY started_at DESC")
        .map_err(|error| format!("无法读取学习记录：{error}"))?;
    let rows = statement
        .query_map([], session_from_row)
        .map_err(|error| format!("无法查询学习记录：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("无法解析学习记录：{error}"))
}

fn load_settings(state: &AppState) -> Result<BTreeMap<String, String>, String> {
    let connection = db::open(&state.database_path)?;
    let mut statement = connection
        .prepare("SELECT key, value FROM app_settings")
        .map_err(|error| format!("无法读取应用设置：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| format!("无法查询应用设置：{error}"))?;
    rows.collect::<Result<BTreeMap<_, _>, _>>()
        .map_err(|error| format!("无法解析应用设置：{error}"))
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
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|error| format!("无法统计学习时长：{error}"))?;
    rows.collect::<Result<HashMap<_, _>, _>>()
        .map_err(|error| format!("无法解析时长统计：{error}"))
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
    let children_total = children
        .get(&Some(id.to_string()))
        .map(|ids| {
            ids.iter()
                .map(|child| total_for(child, children, direct, memo))
                .sum::<i64>()
        })
        .unwrap_or(0);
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
    if let Some(progress) = memo.get(id) {
        return *progress;
    }
    let node = by_id[id];
    if node.progress_mode == ProgressMode::Manual {
        memo.insert(id.to_string(), node.own_progress);
        return node.own_progress;
    }
    let direct = children
        .get(&Some(id.to_string()))
        .cloned()
        .unwrap_or_default();
    let included: Vec<String> = direct
        .into_iter()
        .filter(|child_id| by_id[child_id.as_str()].status != NodeStatus::Skipped)
        .collect();
    let progress = if included.is_empty() {
        node.own_progress
    } else {
        (included
            .iter()
            .map(|child_id| displayed_progress_for(child_id, by_id, children, memo))
            .sum::<i32>() as f64
            / included.len() as f64)
            .round() as i32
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
        children
            .entry(node.parent_id.clone())
            .or_default()
            .push(node.id.clone());
    }
    let mut totals = HashMap::new();
    let mut calculated = HashMap::new();
    let mut result = Vec::with_capacity(nodes.len());
    for node in &nodes {
        result.push(NodeWithStats {
            node: node.clone(),
            direct_seconds: direct.get(&node.id).copied().unwrap_or(0),
            total_seconds: total_for(&node.id, &children, &direct, &mut totals),
            calculated_progress: displayed_progress_for(
                &node.id,
                &by_id,
                &children,
                &mut calculated,
            ),
        });
    }
    Ok(result)
}

pub fn bootstrap(state: &AppState) -> Result<BootstrapData, String> {
    Ok(BootstrapData {
        nodes: load_node_stats(state)?,
        active_timer: load_active_timer(state)?,
        app_info: app_info(state),
    })
}

pub fn list_node_sessions(
    state: &AppState,
    node_id: &str,
    offset: usize,
    limit: usize,
) -> Result<SessionPage, String> {
    let connection = db::open(&state.database_path)?;
    get_node(&connection, node_id)?;
    let limit = limit.clamp(1, 100);
    let mut statement = connection
        .prepare("SELECT id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at FROM study_sessions WHERE node_id = ?1 ORDER BY ended_at DESC, id DESC LIMIT ?2 OFFSET ?3")
        .map_err(|error| format!("无法读取学习记录：{error}"))?;
    let rows = statement
        .query_map(
            params![node_id, limit as i64, offset as i64],
            session_from_row,
        )
        .map_err(|error| format!("无法查询学习记录：{error}"))?;
    let sessions = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("无法解析学习记录：{error}"))?;
    let next_offset = (sessions.len() == limit).then_some(offset + sessions.len());
    Ok(SessionPage {
        sessions,
        next_offset,
    })
}

fn parent_exists(connection: &Connection, parent_id: &str) -> Result<bool, String> {
    connection
        .query_row("SELECT 1 FROM nodes WHERE id = ?1", [parent_id], |_| Ok(()))
        .optional()
        .map(|result| result.is_some())
        .map_err(|error| format!("无法校验父节点：{error}"))
}

fn get_node(connection: &Connection, id: &str) -> Result<Node, String> {
    connection.query_row(
        "SELECT id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at FROM nodes WHERE id = ?1",
        [id], node_from_row,
    ).optional().map_err(|error| format!("无法读取节点：{error}"))?
        .ok_or_else(|| "找不到该节点，它可能已被删除。".to_string())
}

fn next_sort_order(connection: &Connection, parent_id: Option<&str>) -> Result<i64, String> {
    connection
        .query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM nodes WHERE parent_id IS ?1",
            [parent_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("无法计算节点排序：{error}"))
}

pub fn create_node(state: &AppState, input: CreateNodeInput) -> Result<Node, String> {
    let title = normalize_title(&input.title)?;
    let mut connection = db::open(&state.database_path)?;
    if let Some(parent_id) = &input.parent_id {
        if !parent_exists(&connection, parent_id)? {
            return Err("选择的父节点不存在，无法创建子节点。".to_string());
        }
    }
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开始创建节点事务：{error}"))?;
    let id = Uuid::new_v4().to_string();
    let timestamp = now();
    let sort_order = next_sort_order(&transaction, input.parent_id.as_deref())?;
    let progress_mode = ProgressMode::Manual;
    transaction.execute(
        "INSERT INTO nodes (id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, 'not_started', 0, ?4, '', ?5, ?6, ?6)",
        params![id, input.parent_id, title, progress_mode.as_str(), sort_order, timestamp],
    ).map_err(|error| format!("无法创建节点：{error}"))?;
    transaction
        .commit()
        .map_err(|error| format!("无法提交新节点：{error}"))?;
    Ok(Node {
        id,
        parent_id: input.parent_id,
        title,
        status: NodeStatus::NotStarted,
        own_progress: 0,
        progress_mode,
        note: String::new(),
        sort_order,
        created_at: timestamp.clone(),
        updated_at: timestamp,
    })
}

pub fn update_node(state: &AppState, input: UpdateNodeInput) -> Result<Node, String> {
    let connection = db::open(&state.database_path)?;
    let current = get_node(&connection, &input.id)?;
    let title = match input.title {
        Some(value) => normalize_title(&value)?,
        None => current.title.clone(),
    };
    let (status, own_progress) = apply_status_progress(
        current.status.clone(),
        current.own_progress,
        input.status,
        input.own_progress,
    )?;
    let progress_mode = input.progress_mode.unwrap_or(current.progress_mode.clone());
    let note = input.note.unwrap_or(current.note.clone());
    let updated_at = now();
    connection.execute(
        "UPDATE nodes SET title = ?2, status = ?3, own_progress = ?4, progress_mode = ?5, note = ?6, updated_at = ?7 WHERE id = ?1",
        params![current.id, title, status.as_str(), own_progress, progress_mode.as_str(), note, updated_at],
    ).map_err(|error| format!("保存节点失败：{error}"))?;
    Ok(Node {
        title,
        status,
        own_progress,
        progress_mode,
        note,
        updated_at,
        ..current
    })
}

fn normalize_siblings(
    transaction: &Transaction<'_>,
    parent_id: Option<&str>,
    ordered_ids: &[String],
) -> Result<(), String> {
    for (index, id) in ordered_ids.iter().enumerate() {
        transaction
            .execute(
                "UPDATE nodes SET parent_id = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?1",
                params![id, parent_id, index as i64, now()],
            )
            .map_err(|error| format!("无法保存节点排序：{error}"))?;
    }
    Ok(())
}

fn sibling_ids(connection: &Connection, parent_id: Option<&str>) -> Result<Vec<String>, String> {
    let mut statement = connection
        .prepare("SELECT id FROM nodes WHERE parent_id IS ?1 ORDER BY sort_order, created_at")
        .map_err(|error| format!("无法读取同级节点：{error}"))?;
    let rows = statement
        .query_map([parent_id], |row| row.get(0))
        .map_err(|error| format!("无法查询同级节点：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("无法解析同级节点：{error}"))
}

pub fn move_node(state: &AppState, input: MoveNodeInput) -> Result<(), String> {
    let mut connection = db::open(&state.database_path)?;
    let current = get_node(&connection, &input.id)?;
    if let Some(parent_id) = &input.parent_id {
        if !parent_exists(&connection, parent_id)? {
            return Err("目标父节点不存在。".to_string());
        }
    }
    let nodes = load_nodes_raw(state)?;
    if would_create_cycle(&nodes, &input.id, input.parent_id.as_deref()) {
        return Err("不能将节点移动到自身或其后代节点下。".to_string());
    }
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开始移动节点事务：{error}"))?;
    let mut target = sibling_ids(&transaction, input.parent_id.as_deref())?;
    target.retain(|id| id != &input.id);
    let insertion = input.index.min(target.len());
    target.insert(insertion, input.id.clone());
    if current.parent_id != input.parent_id {
        let old: Vec<String> = sibling_ids(&transaction, current.parent_id.as_deref())?
            .into_iter()
            .filter(|id| id != &input.id)
            .collect();
        normalize_siblings(&transaction, current.parent_id.as_deref(), &old)?;
    }
    normalize_siblings(&transaction, input.parent_id.as_deref(), &target)?;
    transaction
        .commit()
        .map_err(|error| format!("无法提交节点移动：{error}"))
}

pub fn delete_summary(state: &AppState, id: &str) -> Result<(usize, usize, i64), String> {
    let connection = db::open(&state.database_path)?;
    let summary: Option<(i64, i64, i64)> = connection
        .query_row(
            "WITH RECURSIVE descendants(id) AS (SELECT id FROM nodes WHERE id = ?1 UNION ALL SELECT nodes.id FROM nodes JOIN descendants ON nodes.parent_id = descendants.id) SELECT (SELECT COUNT(*) FROM descendants), COUNT(study_sessions.id), COALESCE(SUM(study_sessions.duration_seconds), 0) FROM descendants LEFT JOIN study_sessions ON study_sessions.node_id = descendants.id",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| format!("无法统计删除影响：{error}"))?;
    let Some((nodes, sessions, duration)) = summary.filter(|(nodes, _, _)| *nodes > 0) else {
        return Err("找不到要删除的节点。".to_string());
    };
    Ok((nodes as usize, sessions as usize, duration))
}

pub fn delete_node(state: &AppState, id: &str) -> Result<String, String> {
    let connection = db::open(&state.database_path)?;
    let active: Option<String> = connection
        .query_row("WITH RECURSIVE descendants(id) AS (SELECT id FROM nodes WHERE id = ?1 UNION ALL SELECT nodes.id FROM nodes JOIN descendants ON nodes.parent_id = descendants.id) SELECT node_id FROM active_timer WHERE node_id IN (SELECT id FROM descendants) LIMIT 1", [id], |row| row.get(0))
        .optional()
        .map_err(|error| format!("无法检查活动计时器：{error}"))?;
    if active.is_some() {
        return Err("该节点或其子节点正在计时，请先停止或放弃计时器后再删除。".to_string());
    }
    let backup_path = create_protection_backup(state, "before-delete")?;
    let deleted = connection
        .execute("WITH RECURSIVE descendants(id) AS (SELECT id FROM nodes WHERE id = ?1 UNION ALL SELECT nodes.id FROM nodes JOIN descendants ON nodes.parent_id = descendants.id) DELETE FROM nodes WHERE id IN (SELECT id FROM descendants)", [id])
        .map_err(|error| format!("删除节点失败：{error}"))?;
    if deleted == 0 {
        return Err("找不到要删除的节点。".to_string());
    }
    Ok(backup_path)
}

pub fn search_nodes(state: &AppState, query: &str) -> Result<Vec<SearchResult>, String> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let connection = db::open(&state.database_path)?;
    let pattern = format!("%{trimmed}%");
    let mut statement = connection
        .prepare("SELECT id FROM nodes WHERE lower(title) LIKE ?1 OR lower(note) LIKE ?1 ORDER BY updated_at DESC, id LIMIT 50")
        .map_err(|error| format!("无法准备搜索：{error}"))?;
    let matched_ids = statement
        .query_map([pattern], |row| row.get::<_, String>(0))
        .map_err(|error| format!("无法搜索节点：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("无法解析搜索结果：{error}"))?;
    if matched_ids.is_empty() {
        return Ok(Vec::new());
    }
    let stats = load_node_stats(state)?;
    let stats_by_id: HashMap<String, NodeWithStats> = stats
        .iter()
        .cloned()
        .map(|node| (node.node.id.clone(), node))
        .collect();
    let raw: Vec<Node> = stats.iter().map(|node| node.node.clone()).collect();
    Ok(matched_ids
        .into_iter()
        .filter_map(|id| {
            stats_by_id.get(&id).map(|node| SearchResult {
                id: node.node.id.clone(),
                title: node.node.title.clone(),
                path: node_path(&raw, &node.node.id),
                status: node.node.status.clone(),
                calculated_progress: node.calculated_progress,
            })
        })
        .collect())
}

pub fn start_timer(state: &AppState, node_id: &str) -> Result<ActiveTimer, String> {
    let connection = db::open(&state.database_path)?;
    get_node(&connection, node_id)?;
    if let Some(existing) = load_active_timer(state)? {
        return Err(format!(
            "当前正在为“{}”计时，请先停止该计时器。",
            existing.node_id
        ));
    }
    let timer = ActiveTimer {
        node_id: node_id.to_string(),
        started_at: now(),
        accumulated_seconds: 0,
        state: "running".to_string(),
        updated_at: now(),
    };
    connection.execute("INSERT INTO active_timer(id, node_id, started_at, accumulated_seconds, state, updated_at) VALUES (1, ?1, ?2, 0, 'running', ?3)", params![timer.node_id, timer.started_at, timer.updated_at])
        .map_err(|error| format!("无法开始计时：{error}"))?;
    Ok(timer)
}

pub fn stop_timer(state: &AppState, input: StopTimerInput) -> Result<StudySession, String> {
    let mut connection = db::open(&state.database_path)?;
    let timer = connection.query_row("SELECT node_id, started_at, accumulated_seconds, state, updated_at FROM active_timer WHERE id = 1", [], active_timer_from_row)
        .optional().map_err(|error| format!("无法读取活动计时器：{error}"))?.ok_or_else(|| "当前没有正在运行的计时器。".to_string())?;
    let started = DateTime::parse_from_rfc3339(&timer.started_at)
        .map_err(|_| "活动计时器的开始时间已损坏，请放弃后重新开始。".to_string())?
        .with_timezone(&Utc);
    let ended = Utc::now();
    let duration_seconds =
        (ended.signed_duration_since(started).num_seconds() + timer.accumulated_seconds).max(1);
    let timestamp = now();
    let session = StudySession {
        id: Uuid::new_v4().to_string(),
        node_id: timer.node_id,
        started_at: started.to_rfc3339(),
        ended_at: ended.to_rfc3339(),
        duration_seconds,
        note: input.note.trim().to_string(),
        created_at: timestamp.clone(),
        updated_at: timestamp,
    };
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开始停止计时事务：{error}"))?;
    insert_session(&transaction, &session)?;
    transaction
        .execute("DELETE FROM active_timer WHERE id = 1", [])
        .map_err(|error| format!("无法关闭活动计时器：{error}"))?;
    transaction
        .commit()
        .map_err(|error| format!("无法保存学习记录：{error}"))?;
    Ok(session)
}

pub fn discard_timer(state: &AppState) -> Result<(), String> {
    let connection = db::open(&state.database_path)?;
    connection
        .execute("DELETE FROM active_timer WHERE id = 1", [])
        .map_err(|error| format!("无法放弃活动计时器：{error}"))?;
    Ok(())
}

fn insert_session(transaction: &Transaction<'_>, session: &StudySession) -> Result<(), String> {
    transaction.execute(
        "INSERT INTO study_sessions(id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![session.id, session.node_id, session.started_at, session.ended_at, session.duration_seconds, session.note, session.created_at, session.updated_at],
    ).map_err(|error| format!("无法写入学习记录：{error}"))?;
    Ok(())
}

pub fn create_manual_session(
    state: &AppState,
    input: ManualSessionInput,
) -> Result<StudySession, String> {
    if input.duration_minutes <= 0 {
        return Err("补录时长必须大于 0 分钟。".to_string());
    }
    let connection = db::open(&state.database_path)?;
    get_node(&connection, &input.node_id)?;
    let ended = input
        .ended_at
        .as_deref()
        .map(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|time| time.with_timezone(&Utc))
                .map_err(|_| "补录结束时间格式无效。".to_string())
        })
        .transpose()?
        .unwrap_or_else(Utc::now);
    let duration_seconds = input
        .duration_minutes
        .checked_mul(60)
        .ok_or_else(|| "补录时长过大。".to_string())?;
    let timestamp = now();
    let session = StudySession {
        id: Uuid::new_v4().to_string(),
        node_id: input.node_id,
        started_at: (ended - Duration::seconds(duration_seconds)).to_rfc3339(),
        ended_at: ended.to_rfc3339(),
        duration_seconds,
        note: input.note.trim().to_string(),
        created_at: timestamp.clone(),
        updated_at: timestamp,
    };
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| format!("无法开始补录事务：{error}"))?;
    insert_session(&transaction, &session)?;
    transaction
        .commit()
        .map_err(|error| format!("无法保存补录记录：{error}"))?;
    Ok(session)
}

pub fn update_study_session(
    state: &AppState,
    input: UpdateStudySessionInput,
) -> Result<StudySession, String> {
    if input.duration_minutes <= 0 {
        return Err("学习记录时长必须大于 0 分钟。".to_string());
    }
    let duration_seconds = input
        .duration_minutes
        .checked_mul(60)
        .ok_or_else(|| "学习记录时长过大。".to_string())?;
    let connection = db::open(&state.database_path)?;
    let current = connection
        .query_row(
            "SELECT id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at FROM study_sessions WHERE id = ?1",
            [&input.id],
            session_from_row,
        )
        .optional()
        .map_err(|error| format!("无法读取学习记录：{error}"))?
        .ok_or_else(|| "找不到该学习记录，它可能已被删除。".to_string())?;
    let ended = DateTime::parse_from_rfc3339(&current.ended_at)
        .map_err(|_| "学习记录结束时间已损坏，无法编辑。".to_string())?
        .with_timezone(&Utc);
    let updated_at = now();
    let started_at = (ended - Duration::seconds(duration_seconds)).to_rfc3339();
    let note = input.note.trim().to_string();
    connection
        .execute(
            "UPDATE study_sessions SET started_at = ?2, duration_seconds = ?3, note = ?4, updated_at = ?5 WHERE id = ?1",
            params![input.id, started_at, duration_seconds, note, updated_at],
        )
        .map_err(|error| format!("无法保存学习记录：{error}"))?;
    Ok(StudySession {
        started_at,
        duration_seconds,
        note,
        updated_at,
        ..current
    })
}

pub fn delete_study_session(state: &AppState, id: &str) -> Result<(), String> {
    let connection = db::open(&state.database_path)?;
    let deleted = connection
        .execute("DELETE FROM study_sessions WHERE id = ?1", [id])
        .map_err(|error| format!("无法删除学习记录：{error}"))?;
    if deleted == 0 {
        return Err("找不到该学习记录，它可能已被删除。".to_string());
    }
    Ok(())
}

pub fn export_json(state: &AppState) -> Result<String, String> {
    serde_json::to_string_pretty(&create_backup_document(
        load_nodes_raw(state)?,
        load_sessions_raw(state)?,
        load_settings(state)?,
    ))
    .map_err(|error| format!("无法生成 JSON 备份：{error}"))
}

pub fn export_markdown(state: &AppState) -> Result<String, String> {
    Ok(import_export::export_markdown(&load_nodes_raw(state)?))
}
pub fn export_csv(state: &AppState) -> Result<String, String> {
    import_export::export_csv(&load_nodes_raw(state)?)
}

pub fn create_protection_backup(state: &AppState, prefix: &str) -> Result<String, String> {
    fs::create_dir_all(&state.backup_path)
        .map_err(|error| format!("无法创建自动备份目录：{error}"))?;
    let filename = format!(
        "reviewtree-{prefix}-{}.json",
        Utc::now().format("%Y%m%d-%H%M%S-%3f")
    );
    let path = state.backup_path.join(filename);
    fs::write(&path, export_json(state)?)
        .map_err(|error| format!("无法写入自动保护备份：{error}"))?;
    Ok(path.display().to_string())
}

fn validate_import_mode(format: &str, parsed: &ParsedImport, mode: &str) -> Result<(), String> {
    match format {
        "json" if mode != "replace" || !parsed.is_backup => {
            Err("JSON 完整备份只能使用“完整恢复”模式，未写入任何数据。".to_string())
        }
        "markdown" if mode != "append" => Err("Markdown 大纲只能使用“仅新增”模式。".to_string()),
        "csv" if mode != "append" && mode != "upsert" => {
            Err("CSV 只能使用“仅新增”或“按稳定 ID 更新并新增”模式。".to_string())
        }
        "json" | "markdown" | "csv" => Ok(()),
        _ => Err("不支持的导入格式。".to_string()),
    }
}

fn existing_import_counts(state: &AppState) -> Result<(usize, usize, usize), String> {
    let connection = db::open(&state.database_path)?;
    let nodes = connection
        .query_row("SELECT COUNT(*) FROM nodes", [], |row| row.get::<_, i64>(0))
        .map_err(|error| format!("无法统计现有节点：{error}"))?;
    let sessions = connection
        .query_row("SELECT COUNT(*) FROM study_sessions", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|error| format!("无法统计现有学习记录：{error}"))?;
    let settings = connection
        .query_row("SELECT COUNT(*) FROM app_settings", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|error| format!("无法统计现有设置：{error}"))?;
    Ok((nodes as usize, sessions as usize, settings as usize))
}

pub fn preview_import(
    state: &AppState,
    format: &str,
    content: &str,
    mode: &str,
    _target_parent_id: Option<&str>,
) -> Result<ImportPreview, String> {
    let parsed = import_export::parse_input(format, content)?;
    validate_import_mode(format, &parsed, mode)?;
    let plan = if mode == "replace" {
        None
    } else {
        Some(build_import_plan(
            &load_nodes_raw(state)?,
            &parsed,
            mode,
            _target_parent_id,
        )?)
    };
    let max_depth = parsed
        .nodes
        .iter()
        .map(|node| node.depth)
        .max()
        .unwrap_or(0);
    let (
        replace_existing_node_count,
        replace_existing_session_count,
        replace_existing_settings_count,
    ) = if mode == "replace" {
        existing_import_counts(state)?
    } else {
        (0, 0, 0)
    };
    Ok(ImportPreview {
        format: format.to_string(),
        node_count: parsed.nodes.len(),
        session_count: parsed.sessions.len(),
        settings_count: parsed.settings.len(),
        max_depth,
        empty_title_count: 0,
        update_count: plan.as_ref().map_or(0, ImportPlan::update_count),
        create_count: plan
            .as_ref()
            .map_or(parsed.nodes.len(), ImportPlan::create_count),
        replace_existing_node_count,
        replace_existing_session_count,
        replace_existing_settings_count,
        warnings: parsed.warnings,
    })
}

fn insert_node(transaction: &Transaction<'_>, node: &Node) -> Result<(), String> {
    transaction.execute(
        "INSERT INTO nodes(id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![node.id, node.parent_id, node.title, node.status.as_str(), node.own_progress, node.progress_mode.as_str(), node.note, node.sort_order, node.created_at, node.updated_at],
    ).map_err(|error| format!("无法导入节点“{}”：{error}", node.title))?;
    Ok(())
}

struct ImportPlan {
    creates: Vec<Node>,
    updates: Vec<Node>,
}

impl ImportPlan {
    fn create_count(&self) -> usize {
        self.creates.len()
    }

    fn update_count(&self) -> usize {
        self.updates.len()
    }
}

fn validate_final_node_graph(nodes: &[Node]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for node in nodes {
        if !ids.insert(node.id.as_str()) {
            return Err(format!("导入后存在重复节点 ID：{}。", node.id));
        }
    }
    let known: HashSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    for node in nodes {
        if let Some(parent_id) = &node.parent_id {
            if parent_id == &node.id {
                return Err(format!("节点“{}”不能把自己作为父节点。", node.title));
            }
            if !known.contains(parent_id.as_str()) {
                return Err(format!("节点“{}”引用了不存在的父节点。", node.title));
            }
        }
    }
    for node in nodes {
        if would_create_cycle(nodes, &node.id, node.parent_id.as_deref()) {
            return Err("导入会造成节点循环关系，未写入任何数据。".to_string());
        }
    }
    Ok(())
}

fn build_import_plan(
    existing_nodes: &[Node],
    parsed: &ParsedImport,
    mode: &str,
    target_parent_id: Option<&str>,
) -> Result<ImportPlan, String> {
    if let Some(parent_id) = target_parent_id {
        if !existing_nodes.iter().any(|node| node.id == parent_id) {
            return Err("所选导入目标节点已不存在。".to_string());
        }
    }
    let existing_by_id: HashMap<&str, &Node> = existing_nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let mut id_map = HashMap::<String, String>::new();
    for item in &parsed.nodes {
        if let Some(source_id) = &item.source_id {
            let target_id = if mode == "upsert" {
                source_id.clone()
            } else {
                Uuid::new_v4().to_string()
            };
            if id_map.insert(source_id.clone(), target_id).is_some() {
                return Err(format!("导入中存在重复节点 ID：{source_id}。"));
            }
        }
    }

    let mut creates = Vec::new();
    let mut updates = Vec::new();
    for item in &parsed.nodes {
        let id = item
            .source_id
            .as_ref()
            .and_then(|source_id| id_map.get(source_id))
            .cloned()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let parent_id = match &item.source_parent_id {
            Some(parent_id) => id_map
                .get(parent_id)
                .cloned()
                .or_else(|| Some(parent_id.clone())),
            None => target_parent_id.map(str::to_string),
        };
        let timestamp = now();
        let node = Node {
            id: id.clone(),
            parent_id,
            title: item.title.clone(),
            status: item.status.clone(),
            own_progress: item.own_progress,
            progress_mode: item.progress_mode.clone(),
            note: item.note.clone(),
            sort_order: item.sort_order,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        if mode == "upsert" && existing_by_id.contains_key(id.as_str()) {
            updates.push(node);
        } else {
            creates.push(node);
        }
    }

    let mut final_by_id: HashMap<String, Node> = existing_nodes
        .iter()
        .cloned()
        .map(|node| (node.id.clone(), node))
        .collect();
    for node in creates.iter().chain(updates.iter()) {
        final_by_id.insert(node.id.clone(), node.clone());
    }
    let final_nodes: Vec<Node> = final_by_id.into_values().collect();
    validate_final_node_graph(&final_nodes)?;
    Ok(ImportPlan { creates, updates })
}

fn execute_import_plan(state: &AppState, plan: ImportPlan) -> Result<(usize, usize), String> {
    let existing_ids: HashSet<String> = load_nodes_raw(state)?
        .into_iter()
        .map(|node| node.id)
        .collect();
    let mut connection = db::open(&state.database_path)?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开始批量导入事务：{error}"))?;
    let mut available_ids = existing_ids;
    let mut pending = plan.creates;
    let created = pending.len();
    while !pending.is_empty() {
        let before = pending.len();
        let mut remaining = Vec::new();
        for node in pending {
            if node
                .parent_id
                .as_deref()
                .is_none_or(|parent_id| available_ids.contains(parent_id))
            {
                insert_node(&transaction, &node)?;
                available_ids.insert(node.id.clone());
            } else {
                remaining.push(node);
            }
        }
        if remaining.len() == before {
            return Err("导入父子关系无法写入，事务已回滚。".to_string());
        }
        pending = remaining;
    }
    let updated = plan.updates.len();
    for node in plan.updates {
        transaction.execute("UPDATE nodes SET parent_id=?2,title=?3,status=?4,own_progress=?5,progress_mode=?6,note=?7,sort_order=?8,updated_at=?9 WHERE id=?1", params![node.id, node.parent_id, node.title, node.status.as_str(), node.own_progress, node.progress_mode.as_str(), node.note, node.sort_order, node.updated_at])
            .map_err(|error| format!("无法更新导入节点：{error}"))?;
    }
    transaction
        .commit()
        .map_err(|error| format!("无法提交批量导入：{error}"))?;
    Ok((created, updated))
}

fn restore_backup(state: &AppState, parsed: ParsedImport) -> Result<(usize, usize), String> {
    let mut connection = db::open(&state.database_path)?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开始恢复事务：{error}"))?;
    transaction
        .execute("DELETE FROM active_timer", [])
        .map_err(|error| format!("无法清理活动计时器：{error}"))?;
    transaction
        .execute("DELETE FROM nodes", [])
        .map_err(|error| format!("无法清理旧节点：{error}"))?;
    let mut inserted = HashSet::new();
    let mut pending = parsed.nodes.clone();
    while !pending.is_empty() {
        let before = pending.len();
        let mut remaining = Vec::new();
        for node in pending {
            if node
                .source_parent_id
                .as_deref()
                .is_none_or(|parent| inserted.contains(parent))
            {
                let id = node
                    .source_id
                    .clone()
                    .ok_or_else(|| "完整备份节点缺少 ID。".to_string())?;
                let created_at = node.created_at.unwrap_or_else(now);
                let updated_at = node.updated_at.unwrap_or_else(now);
                insert_node(
                    &transaction,
                    &Node {
                        id: id.clone(),
                        parent_id: node.source_parent_id,
                        title: node.title,
                        status: node.status,
                        own_progress: node.own_progress,
                        progress_mode: node.progress_mode,
                        note: node.note,
                        sort_order: node.sort_order,
                        created_at,
                        updated_at,
                    },
                )?;
                inserted.insert(id);
            } else {
                remaining.push(node);
            }
        }
        if remaining.len() == before {
            return Err("备份父子关系无法恢复，事务已回滚。".to_string());
        }
        pending = remaining;
    }
    for session in &parsed.sessions {
        insert_session(&transaction, session)?;
    }
    transaction
        .execute("DELETE FROM app_settings", [])
        .map_err(|error| format!("无法恢复应用设置：{error}"))?;
    for (key, value) in &parsed.settings {
        transaction
            .execute(
                "INSERT INTO app_settings(key, value, updated_at) VALUES (?1, ?2, ?3)",
                params![key, value, now()],
            )
            .map_err(|error| format!("无法恢复应用设置：{error}"))?;
    }
    transaction
        .commit()
        .map_err(|error| format!("无法提交备份恢复：{error}"))?;
    Ok((inserted.len(), parsed.sessions.len()))
}

pub fn run_import(state: &AppState, input: ImportRequest) -> Result<ImportResult, String> {
    let parsed = import_export::parse_input(&input.format, &input.content)?;
    validate_import_mode(&input.format, &parsed, &input.mode)?;
    let plan = if input.mode == "replace" {
        None
    } else {
        Some(build_import_plan(
            &load_nodes_raw(state)?,
            &parsed,
            &input.mode,
            input.target_parent_id.as_deref(),
        )?)
    };
    let backup_path = create_protection_backup(state, "before-import")?;
    let (created, updated) = if input.mode == "replace" {
        restore_backup(state, parsed)?
    } else {
        execute_import_plan(state, plan.expect("non-replace import has a plan"))?
    };
    Ok(ImportResult {
        created,
        updated,
        backup_path,
    })
}

pub fn write_export_file(path: &str, content: &str) -> Result<(), String> {
    let target = PathBuf::from(path);
    if target.exists() {
        return Err("导出目标已存在，请换一个文件名以避免覆盖。".to_string());
    }
    let parent = target
        .parent()
        .ok_or_else(|| "导出路径无效。".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("无法创建导出目录：{error}"))?;
    fs::write(target, content).map_err(|error| format!("无法写入导出文件：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    fn temporary_state() -> AppState {
        let root = std::env::temp_dir().join(format!("reviewtree-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let state = AppState {
            database_path: root.join("test.sqlite3"),
            backup_path: root.join("backups"),
            log_path: root.join("logs"),
        };
        db::migrate(&state.database_path).unwrap();
        state
    }

    #[test]
    fn repository_crud_move_and_time_aggregation() {
        let state = temporary_state();
        let root = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "Java".into(),
            },
        )
        .unwrap();
        let child = create_node(
            &state,
            CreateNodeInput {
                parent_id: Some(root.id.clone()),
                title: "JVM".into(),
            },
        )
        .unwrap();
        create_manual_session(
            &state,
            ManualSessionInput {
                node_id: child.id.clone(),
                duration_minutes: 45,
                ended_at: None,
                note: String::new(),
            },
        )
        .unwrap();
        let stats = load_node_stats(&state).unwrap();
        assert_eq!(
            stats
                .iter()
                .find(|item| item.node.id == root.id)
                .unwrap()
                .total_seconds,
            2700
        );
        assert!(move_node(
            &state,
            MoveNodeInput {
                id: root.id,
                parent_id: Some(child.id),
                index: 0
            }
        )
        .is_err());
    }

    #[test]
    fn session_pages_can_be_edited_and_deleted_without_bootstrap_payload() {
        let state = temporary_state();
        let node = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "分页记录".into(),
            },
        )
        .unwrap();
        let first = create_manual_session(
            &state,
            ManualSessionInput {
                node_id: node.id.clone(),
                duration_minutes: 10,
                ended_at: Some("2026-01-01T10:00:00+00:00".into()),
                note: "第一条".into(),
            },
        )
        .unwrap();
        create_manual_session(
            &state,
            ManualSessionInput {
                node_id: node.id.clone(),
                duration_minutes: 20,
                ended_at: Some("2026-01-01T11:00:00+00:00".into()),
                note: "第二条".into(),
            },
        )
        .unwrap();
        let page = list_node_sessions(&state, &node.id, 0, 1).unwrap();
        assert_eq!(page.sessions.len(), 1);
        assert_eq!(page.next_offset, Some(1));
        let updated = update_study_session(
            &state,
            UpdateStudySessionInput {
                id: first.id.clone(),
                duration_minutes: 15,
                note: "修正后的说明".into(),
            },
        )
        .unwrap();
        assert_eq!(updated.duration_seconds, 900);
        assert_eq!(updated.note, "修正后的说明");
        delete_study_session(&state, &first.id).unwrap();
        assert_eq!(
            list_node_sessions(&state, &node.id, 0, 30)
                .unwrap()
                .sessions
                .len(),
            1
        );
        assert_eq!(bootstrap(&state).unwrap().nodes.len(), 1);
    }

    #[test]
    fn recursive_delete_summary_counts_descendants_in_one_query() {
        let state = temporary_state();
        let root = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "根".into(),
            },
        )
        .unwrap();
        let child = create_node(
            &state,
            CreateNodeInput {
                parent_id: Some(root.id.clone()),
                title: "子".into(),
            },
        )
        .unwrap();
        create_manual_session(
            &state,
            ManualSessionInput {
                node_id: child.id,
                duration_minutes: 12,
                ended_at: None,
                note: String::new(),
            },
        )
        .unwrap();
        assert_eq!(delete_summary(&state, &root.id).unwrap(), (2, 1, 720));
        delete_node(&state, &root.id).unwrap();
        assert!(load_nodes_raw(&state).unwrap().is_empty());
    }

    #[test]
    #[ignore = "性能基线：10,000 节点和 50,000 条学习记录"]
    fn performance_baseline_for_large_local_library() {
        let state = temporary_state();
        let mut connection = db::open(&state.database_path).unwrap();
        let transaction = connection.transaction().unwrap();
        let timestamp = now();
        for index in 0..10_000 {
            transaction
                .execute(
                    "INSERT INTO nodes(id, parent_id, title, status, own_progress, progress_mode, note, sort_order, created_at, updated_at) VALUES (?1, NULL, ?2, 'not_started', 0, 'manual', '', ?3, ?4, ?4)",
                    params![format!("node-{index}"), format!("Node {index}"), index, timestamp],
                )
                .unwrap();
        }
        for index in 0..50_000 {
            let node_index = index % 10_000;
            transaction
                .execute(
                    "INSERT INTO study_sessions(id, node_id, started_at, ended_at, duration_seconds, note, created_at, updated_at) VALUES (?1, ?2, ?3, ?3, 60, '', ?3, ?3)",
                    params![format!("session-{index}"), format!("node-{node_index}"), timestamp],
                )
                .unwrap();
        }
        transaction.commit().unwrap();

        let bootstrap_started = Instant::now();
        let loaded = bootstrap(&state).unwrap();
        let bootstrap_elapsed = bootstrap_started.elapsed();
        let search_started = Instant::now();
        let results = search_nodes(&state, "Node 9999").unwrap();
        let search_elapsed = search_started.elapsed();
        assert_eq!(loaded.nodes.len(), 10_000);
        assert_eq!(results.len(), 1);
        eprintln!(
            "PERF bootstrap_ms={} search_ms={}",
            bootstrap_elapsed.as_millis(),
            search_elapsed.as_millis()
        );
    }

    #[test]
    fn json_restore_round_trip() {
        let state = temporary_state();
        create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "PHP".into(),
            },
        )
        .unwrap();
        let json = export_json(&state).unwrap();
        run_import(
            &state,
            ImportRequest {
                format: "json".into(),
                content: json,
                mode: "replace".into(),
                target_parent_id: None,
            },
        )
        .unwrap();
        assert_eq!(load_nodes_raw(&state).unwrap().len(), 1);
    }

    fn add_setting(state: &AppState, key: &str, value: &str) {
        let connection = db::open(&state.database_path).unwrap();
        connection
            .execute(
                "INSERT INTO app_settings(key, value, updated_at) VALUES (?1, ?2, ?3)",
                params![key, value, now()],
            )
            .unwrap();
    }

    fn csv_content(rows: &[(&str, &str, &str)]) -> String {
        let mut content =
            "id,parent_id,path,title,status,own_progress,progress_mode,note,sort_order\n"
                .to_string();
        for (index, (id, parent_id, title)) in rows.iter().enumerate() {
            content.push_str(&format!(
                "{id},{parent_id},,{title},not_started,0,manual,,{index}\n"
            ));
        }
        content
    }

    fn run_csv(state: &AppState, content: String, mode: &str) -> Result<ImportResult, String> {
        run_import(
            state,
            ImportRequest {
                format: "csv".into(),
                content,
                mode: mode.into(),
                target_parent_id: None,
            },
        )
    }

    #[test]
    fn json_only_accepts_replace_mode() {
        let state = temporary_state();
        create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "Java".into(),
            },
        )
        .unwrap();
        let json = export_json(&state).unwrap();
        for mode in ["append", "upsert"] {
            let error = run_import(
                &state,
                ImportRequest {
                    format: "json".into(),
                    content: json.clone(),
                    mode: mode.into(),
                    target_parent_id: None,
                },
            )
            .unwrap_err();
            assert!(error.contains("JSON 完整备份只能使用“完整恢复”模式"));
        }
        assert_eq!(load_nodes_raw(&state).unwrap().len(), 1);
    }

    #[test]
    fn csv_upsert_rejects_cross_row_cycle_without_changing_database() {
        let state = temporary_state();
        let a = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "A".into(),
            },
        )
        .unwrap();
        let c = create_node(
            &state,
            CreateNodeInput {
                parent_id: Some(a.id.clone()),
                title: "C".into(),
            },
        )
        .unwrap();
        let b = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "B".into(),
            },
        )
        .unwrap();
        let content = csv_content(&[
            (&a.id, &b.id, "A"),
            (&b.id, &c.id, "B"),
            (&c.id, &a.id, "C"),
        ]);

        let error = run_csv(&state, content, "upsert").unwrap_err();
        assert!(error.contains("循环"));
        let nodes = load_nodes_raw(&state).unwrap();
        assert_eq!(
            nodes.iter().find(|node| node.id == a.id).unwrap().parent_id,
            None
        );
        assert_eq!(
            nodes.iter().find(|node| node.id == b.id).unwrap().parent_id,
            None
        );
        assert_eq!(
            nodes.iter().find(|node| node.id == c.id).unwrap().parent_id,
            Some(a.id)
        );
    }

    #[test]
    fn csv_upsert_rejects_self_cycle_and_missing_parent_before_writing() {
        let state = temporary_state();
        let node = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "A".into(),
            },
        )
        .unwrap();
        let self_cycle = csv_content(&[(&node.id, &node.id, "A")]);
        assert!(run_csv(&state, self_cycle, "upsert")
            .unwrap_err()
            .contains("自己"));
        let orphan = csv_content(&[(&node.id, "missing-parent", "A")]);
        assert!(run_csv(&state, orphan, "upsert")
            .unwrap_err()
            .contains("不存在的父节点"));
        assert_eq!(load_nodes_raw(&state).unwrap()[0].parent_id, None);
    }

    #[test]
    fn csv_upsert_accepts_multi_node_move_when_final_graph_is_valid() {
        let state = temporary_state();
        let a = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "A".into(),
            },
        )
        .unwrap();
        let b = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "B".into(),
            },
        )
        .unwrap();
        let c = create_node(
            &state,
            CreateNodeInput {
                parent_id: Some(a.id.clone()),
                title: "C".into(),
            },
        )
        .unwrap();
        let result = run_csv(
            &state,
            csv_content(&[(&a.id, "", "A"), (&b.id, &a.id, "B"), (&c.id, &b.id, "C")]),
            "upsert",
        )
        .unwrap();
        assert_eq!((result.created, result.updated), (0, 3));
        let nodes = load_nodes_raw(&state).unwrap();
        assert_eq!(
            nodes.iter().find(|node| node.id == b.id).unwrap().parent_id,
            Some(a.id)
        );
        assert_eq!(
            nodes.iter().find(|node| node.id == c.id).unwrap().parent_id,
            Some(b.id)
        );
    }

    #[test]
    fn csv_preview_counts_match_append_and_upsert_execution() {
        let append_state = temporary_state();
        let upsert_state = temporary_state();
        let mut append_rows = Vec::new();
        let mut upsert_rows = Vec::new();
        for index in 0..10 {
            if index < 4 {
                let append = create_node(
                    &append_state,
                    CreateNodeInput {
                        parent_id: None,
                        title: format!("旧节点 {index}"),
                    },
                )
                .unwrap();
                let upsert = create_node(
                    &upsert_state,
                    CreateNodeInput {
                        parent_id: None,
                        title: format!("旧节点 {index}"),
                    },
                )
                .unwrap();
                append_rows.push((append.id, String::new(), format!("导入节点 {index}")));
                upsert_rows.push((upsert.id, String::new(), format!("导入节点 {index}")));
            } else {
                let row = (
                    format!("new-{index}"),
                    String::new(),
                    format!("导入节点 {index}"),
                );
                append_rows.push(row.clone());
                upsert_rows.push(row);
            }
        }
        let append_refs: Vec<(&str, &str, &str)> = append_rows
            .iter()
            .map(|(id, parent_id, title)| (id.as_str(), parent_id.as_str(), title.as_str()))
            .collect();
        let upsert_refs: Vec<(&str, &str, &str)> = upsert_rows
            .iter()
            .map(|(id, parent_id, title)| (id.as_str(), parent_id.as_str(), title.as_str()))
            .collect();
        let append_content = csv_content(&append_refs);
        let upsert_content = csv_content(&upsert_refs);

        let append_preview =
            preview_import(&append_state, "csv", &append_content, "append", None).unwrap();
        assert_eq!(
            (append_preview.create_count, append_preview.update_count),
            (10, 0)
        );
        let append_result = run_csv(&append_state, append_content, "append").unwrap();
        assert_eq!((append_result.created, append_result.updated), (10, 0));

        let upsert_preview =
            preview_import(&upsert_state, "csv", &upsert_content, "upsert", None).unwrap();
        assert_eq!(
            (upsert_preview.create_count, upsert_preview.update_count),
            (6, 4)
        );
        let upsert_result = run_csv(&upsert_state, upsert_content, "upsert").unwrap();
        assert_eq!((upsert_result.created, upsert_result.updated), (6, 4));
    }

    #[test]
    fn error_log_rotates_after_reaching_size_limit() {
        let state = temporary_state();
        fs::create_dir_all(&state.log_path).unwrap();
        let log_path = state.log_path.join("reviewtree.log");
        fs::write(&log_path, vec![b'x'; MAX_ERROR_LOG_BYTES as usize]).unwrap();

        append_error_log(&state.log_path, "导入失败").unwrap();

        let archive = fs::read(state.log_path.join("reviewtree.log.1")).unwrap();
        assert_eq!(archive.len(), MAX_ERROR_LOG_BYTES as usize);
        let current = fs::read_to_string(log_path).unwrap();
        assert!(current.contains("ERROR\t导入失败"));
    }

    #[test]
    fn json_replace_restores_nodes_sessions_settings_and_creates_backup() {
        let state = temporary_state();
        let node = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "Redis".into(),
            },
        )
        .unwrap();
        create_manual_session(
            &state,
            ManualSessionInput {
                node_id: node.id,
                duration_minutes: 30,
                ended_at: None,
                note: "持久化".into(),
            },
        )
        .unwrap();
        add_setting(&state, "theme", "dark");
        let json = export_json(&state).unwrap();

        let connection = db::open(&state.database_path).unwrap();
        connection.execute("DELETE FROM nodes", []).unwrap();
        connection.execute("DELETE FROM app_settings", []).unwrap();

        let result = run_import(
            &state,
            ImportRequest {
                format: "json".into(),
                content: json,
                mode: "replace".into(),
                target_parent_id: None,
            },
        )
        .unwrap();
        assert_eq!(result.created, 1);
        assert!(std::path::Path::new(&result.backup_path).exists());
        assert_eq!(load_nodes_raw(&state).unwrap().len(), 1);
        assert_eq!(load_sessions_raw(&state).unwrap().len(), 1);
        assert_eq!(
            load_settings(&state).unwrap().get("theme"),
            Some(&"dark".to_string())
        );
    }

    #[test]
    fn failed_json_restore_rolls_back_existing_data() {
        let state = temporary_state();
        create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "保留节点".into(),
            },
        )
        .unwrap();
        let mut document: BackupDocument =
            serde_json::from_str(&export_json(&state).unwrap()).unwrap();
        let session = StudySession {
            id: "duplicate-session".into(),
            node_id: document.nodes[0].id.clone(),
            started_at: "2026-01-01T00:00:00+00:00".into(),
            ended_at: "2026-01-01T00:01:00+00:00".into(),
            duration_seconds: 60,
            note: String::new(),
            created_at: "2026-01-01T00:01:00+00:00".into(),
            updated_at: "2026-01-01T00:01:00+00:00".into(),
        };
        document.study_sessions = vec![session.clone(), session];
        let error = run_import(
            &state,
            ImportRequest {
                format: "json".into(),
                content: serde_json::to_string(&document).unwrap(),
                mode: "replace".into(),
                target_parent_id: None,
            },
        )
        .unwrap_err();
        assert!(error.contains("无法写入学习记录"));
        assert_eq!(load_nodes_raw(&state).unwrap()[0].title, "保留节点");
    }

    #[test]
    fn json_preview_matches_replace_semantics() {
        let state = temporary_state();
        let node = create_node(
            &state,
            CreateNodeInput {
                parent_id: None,
                title: "MySQL".into(),
            },
        )
        .unwrap();
        create_manual_session(
            &state,
            ManualSessionInput {
                node_id: node.id,
                duration_minutes: 20,
                ended_at: None,
                note: String::new(),
            },
        )
        .unwrap();
        add_setting(&state, "density", "compact");
        let json = export_json(&state).unwrap();
        let preview = preview_import(&state, "json", &json, "replace", None).unwrap();
        assert_eq!(preview.node_count, 1);
        assert_eq!(preview.session_count, 1);
        assert_eq!(preview.settings_count, 1);
        assert_eq!(preview.replace_existing_node_count, 1);
        assert_eq!(preview.replace_existing_session_count, 1);
        assert_eq!(preview.replace_existing_settings_count, 1);
    }
}
