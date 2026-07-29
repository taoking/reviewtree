use crate::models::{Node, NodeStatus, ProgressMode};
use std::collections::{HashMap, HashSet};

pub fn normalize_title(value: &str) -> Result<String, String> {
    let title = value.trim();
    if title.is_empty() {
        return Err("节点标题不能为空。".to_string());
    }
    Ok(title.to_string())
}

pub fn apply_status_progress(
    previous_status: NodeStatus,
    previous_progress: i32,
    requested_status: Option<NodeStatus>,
    requested_progress: Option<i32>,
) -> Result<(NodeStatus, i32), String> {
    let mut status = requested_status.unwrap_or(previous_status);
    let mut progress = requested_progress.unwrap_or(previous_progress);
    if !(0..=100).contains(&progress) {
        return Err("进度必须在 0 到 100 之间。".to_string());
    }

    if requested_progress.is_some() {
        status = match progress {
            100 => NodeStatus::Completed,
            1..=99 => NodeStatus::InProgress,
            _ if matches!(status, NodeStatus::Paused | NodeStatus::Skipped) => status,
            _ => NodeStatus::NotStarted,
        };
    } else {
        match status {
            NodeStatus::Completed => progress = 100,
            NodeStatus::NotStarted => progress = 0,
            NodeStatus::InProgress if progress == 0 => progress = 1,
            NodeStatus::Paused | NodeStatus::Skipped | NodeStatus::InProgress => {}
        }
    }
    Ok((status, progress))
}

pub fn validate_status_progress(status: &NodeStatus, progress: i32) -> Result<(), String> {
    if !(0..=100).contains(&progress) {
        return Err("进度必须在 0 到 100 之间。".to_string());
    }
    match status {
        NodeStatus::Completed if progress != 100 => Err("已完成节点的进度必须为 100。".to_string()),
        NodeStatus::NotStarted if progress != 0 => Err("未开始节点的进度必须为 0。".to_string()),
        NodeStatus::InProgress if !(1..=99).contains(&progress) => {
            Err("进行中节点的进度必须在 1 到 99 之间。".to_string())
        }
        _ => Ok(()),
    }
}

#[allow(dead_code)]
pub fn calculated_progress(node: &Node, children: &[&Node]) -> i32 {
    if node.progress_mode == ProgressMode::Manual {
        return node.own_progress;
    }
    let applicable: Vec<&Node> = children
        .iter()
        .copied()
        .filter(|child| child.status != NodeStatus::Skipped)
        .collect();
    if applicable.is_empty() {
        return node.own_progress;
    }
    let total: i32 = applicable.iter().map(|child| child.own_progress).sum();
    (total as f64 / applicable.len() as f64).round() as i32
}

pub fn would_create_cycle(nodes: &[Node], node_id: &str, target_parent_id: Option<&str>) -> bool {
    let parents: HashMap<&str, Option<&str>> = nodes
        .iter()
        .map(|node| (node.id.as_str(), node.parent_id.as_deref()))
        .collect();
    let mut cursor = target_parent_id;
    let mut seen = HashSet::new();
    while let Some(parent_id) = cursor {
        if parent_id == node_id || !seen.insert(parent_id) {
            return true;
        }
        cursor = parents.get(parent_id).copied().flatten();
    }
    false
}

pub fn node_path(nodes: &[Node], node_id: &str) -> String {
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let mut parts = Vec::new();
    let mut cursor = by_id.get(node_id).copied();
    let mut seen = HashSet::new();
    while let Some(node) = cursor {
        if !seen.insert(node.id.as_str()) {
            break;
        }
        parts.push(node.title.clone());
        cursor = node
            .parent_id
            .as_deref()
            .and_then(|id| by_id.get(id).copied());
    }
    parts.reverse();
    parts.join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Node, NodeStatus, ProgressMode};

    fn node(id: &str, parent_id: Option<&str>, progress: i32, status: NodeStatus) -> Node {
        Node {
            id: id.to_string(),
            parent_id: parent_id.map(str::to_string),
            title: id.to_string(),
            status,
            own_progress: progress,
            progress_mode: ProgressMode::Children,
            note: String::new(),
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn status_and_progress_follow_rules() {
        assert_eq!(
            apply_status_progress(NodeStatus::NotStarted, 0, Some(NodeStatus::Completed), None)
                .unwrap(),
            (NodeStatus::Completed, 100)
        );
        assert_eq!(
            apply_status_progress(NodeStatus::NotStarted, 0, None, Some(60)).unwrap(),
            (NodeStatus::InProgress, 60)
        );
        assert_eq!(
            apply_status_progress(
                NodeStatus::InProgress,
                60,
                Some(NodeStatus::NotStarted),
                None
            )
            .unwrap(),
            (NodeStatus::NotStarted, 0)
        );
    }

    #[test]
    fn imported_status_and_progress_must_be_consistent() {
        assert!(validate_status_progress(&NodeStatus::Completed, 100).is_ok());
        assert!(validate_status_progress(&NodeStatus::Paused, 35).is_ok());
        assert!(validate_status_progress(&NodeStatus::Completed, 99).is_err());
        assert!(validate_status_progress(&NodeStatus::NotStarted, 1).is_err());
        assert!(validate_status_progress(&NodeStatus::InProgress, 0).is_err());
    }

    #[test]
    fn skipped_children_do_not_affect_progress() {
        let parent = node("parent", None, 10, NodeStatus::InProgress);
        let done = node("done", Some("parent"), 100, NodeStatus::Completed);
        let skipped = node("skip", Some("parent"), 0, NodeStatus::Skipped);
        assert_eq!(calculated_progress(&parent, &[&done, &skipped]), 100);
        assert_eq!(calculated_progress(&parent, &[&skipped]), 10);
    }

    #[test]
    fn cycles_and_paths_are_detected() {
        let parent = node("parent", None, 0, NodeStatus::NotStarted);
        let child = node("child", Some("parent"), 0, NodeStatus::NotStarted);
        let nodes = vec![parent, child];
        assert!(would_create_cycle(&nodes, "parent", Some("child")));
        assert_eq!(node_path(&nodes, "child"), "parent / child");
    }
}
