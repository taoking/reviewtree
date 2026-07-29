use chrono::Utc;
use rusqlite::{Connection, OptionalExtension};
use std::fs;
use std::path::Path;

const INITIAL_SCHEMA: &str = include_str!("../migrations/001_initial.sql");

pub fn open(path: &Path) -> Result<Connection, String> {
    let connection =
        Connection::open(path).map_err(|error| format!("无法打开本地数据库：{error}"))?;
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|error| format!("无法启用数据库外键约束：{error}"))?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|error| format!("无法配置数据库连接：{error}"))?;
    Ok(connection)
}

pub fn migrate(path: &Path) -> Result<(), String> {
    let mut connection = open(path)?;
    let applied: Option<i64> = connection
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_migrations'",
            [],
            |_| Ok(1),
        )
        .optional()
        .map_err(|error| format!("无法检查数据库迁移状态：{error}"))?;
    if applied.is_some() {
        let version: Option<i64> = connection
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("无法读取数据库迁移记录：{error}"))?;
        if version.is_some() {
            return Ok(());
        }
    }
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开始数据库迁移事务：{error}"))?;
    transaction
        .execute_batch(INITIAL_SCHEMA)
        .map_err(|error| format!("数据库迁移失败，未写入不完整结构：{error}"))?;
    transaction
        .execute(
            "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (1, ?1)",
            [Utc::now().to_rfc3339()],
        )
        .map_err(|error| format!("无法记录数据库迁移：{error}"))?;
    transaction
        .commit()
        .map_err(|error| format!("无法提交数据库迁移：{error}"))
}

pub fn copy_database(source: &Path, target: &Path) -> Result<(), String> {
    if !source.exists() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("无法创建备份目录：{error}"))?;
    }
    fs::copy(source, target).map_err(|error| format!("无法创建数据库保护备份：{error}"))?;
    Ok(())
}
