use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub scope: String,
    pub source_agent: String,
    pub status: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub id: String,
    pub src_id: String,
    pub dst_id: String,
    pub rel: String,
    pub weight: f64,
    pub note: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphPayload {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub node_id: String,
    pub prev_json: String,
    pub reason: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentEvent {
    pub id: String,
    pub agent: String,
    pub tool: String,
    pub query_summary: String,
    pub node_ids: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateNodeInput {
    pub kind: String,
    pub title: String,
    pub content: String,
    pub scope: Option<String>,
    pub source_agent: Option<String>,
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateNodeInput {
    pub id: String,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub content: Option<String>,
    pub scope: Option<String>,
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateEdgeInput {
    pub src_id: String,
    pub dst_id: String,
    pub rel: String,
    pub weight: Option<f64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub total_nodes: i64,
    pub active_nodes: i64,
    pub proposed_nodes: i64,
    pub total_edges: i64,
    pub total_events: i64,
    pub db_path: String,
}

pub struct ContextDb {
    conn: Connection,
    pub path: PathBuf,
}

impl ContextDb {
    pub fn open_default() -> Result<Self, String> {
        let dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("context-hub");
        fs::create_dir_all(&dir).map_err(|e| format!("create config dir: {e}"))?;
        let path = dir.join("context.sqlite");
        Self::open_at(path)
    }

    pub fn open_at(path: PathBuf) -> Result<Self, String> {
        let conn = Connection::open(&path).map_err(|e| format!("open sqlite: {e}"))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|e| format!("pragma: {e}"))?;
        let mut db = Self { conn, path };
        db.init_schema()?;
        db.seed_if_empty()?;
        Ok(db)
    }

    fn init_schema(&mut self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS nodes (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    title TEXT NOT NULL,
                    content TEXT NOT NULL,
                    scope TEXT NOT NULL DEFAULT 'global',
                    source_agent TEXT NOT NULL DEFAULT 'user',
                    status TEXT NOT NULL DEFAULT 'active',
                    tags_json TEXT NOT NULL DEFAULT '[]',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS edges (
                    id TEXT PRIMARY KEY,
                    src_id TEXT NOT NULL,
                    dst_id TEXT NOT NULL,
                    rel TEXT NOT NULL,
                    weight REAL NOT NULL DEFAULT 1.0,
                    note TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL,
                    UNIQUE(src_id, dst_id, rel),
                    FOREIGN KEY(src_id) REFERENCES nodes(id) ON DELETE CASCADE,
                    FOREIGN KEY(dst_id) REFERENCES nodes(id) ON DELETE CASCADE
                );
                CREATE INDEX IF NOT EXISTS idx_edges_src ON edges(src_id, rel);
                CREATE INDEX IF NOT EXISTS idx_edges_dst ON edges(dst_id, rel);

                CREATE TABLE IF NOT EXISTS snapshots (
                    id TEXT PRIMARY KEY,
                    node_id TEXT NOT NULL,
                    prev_json TEXT NOT NULL,
                    reason TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_snapshots_node ON snapshots(node_id);

                CREATE TABLE IF NOT EXISTS agent_events (
                    id TEXT PRIMARY KEY,
                    agent TEXT NOT NULL,
                    tool TEXT NOT NULL,
                    query_summary TEXT NOT NULL,
                    node_ids_json TEXT NOT NULL DEFAULT '[]',
                    created_at TEXT NOT NULL
                );

                CREATE VIRTUAL TABLE IF NOT EXISTS nodes_fts USING fts5(
                    title, content, tags_json, scope,
                    content='nodes', content_rowid='rowid'
                );

                CREATE TRIGGER IF NOT EXISTS nodes_ai AFTER INSERT ON nodes BEGIN
                    INSERT INTO nodes_fts(rowid, title, content, tags_json, scope)
                    VALUES (new.rowid, new.title, new.content, new.tags_json, new.scope);
                END;

                CREATE TRIGGER IF NOT EXISTS nodes_ad AFTER DELETE ON nodes BEGIN
                    INSERT INTO nodes_fts(nodes_fts, rowid, title, content, tags_json, scope)
                    VALUES ('delete', old.rowid, old.title, old.content, old.tags_json, old.scope);
                END;

                CREATE TRIGGER IF NOT EXISTS nodes_au AFTER UPDATE ON nodes BEGIN
                    INSERT INTO nodes_fts(nodes_fts, rowid, title, content, tags_json, scope)
                    VALUES ('delete', old.rowid, old.title, old.content, old.tags_json, old.scope);
                    INSERT INTO nodes_fts(rowid, title, content, tags_json, scope)
                    VALUES (new.rowid, new.title, new.content, new.tags_json, new.scope);
                END;",
            )
            .map_err(|e| format!("init schema: {e}"))
    }

    fn seed_if_empty(&mut self) -> Result<(), String> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM nodes", [], |r| r.get(0))
            .unwrap_or(0);
        if count > 0 {
            return Ok(());
        }

        let proj_pk = self.create_node(CreateNodeInput {
            kind: "project".into(),
            title: "port-killer".into(),
            content: "Windows tray utility in E:\\Projects\\port-killer. Lists IPv4/IPv6 TCP dev ports mapped to inferred repo names with 1-click kill/tree kill. Installed at E:\\Projects\\built-apps\\port-killer.exe.".into(),
            scope: Some("port-killer".into()),
            source_agent: Some("antigravity".into()),
            status: Some("active".into()),
            tags: Some(vec!["rust".into(), "windows".into(), "tray".into()]),
        })?;

        let proj_ch = self.create_node(CreateNodeInput {
            kind: "project".into(),
            title: "context-hub".into(),
            content: "Central AI Memory & Context Graph Hub in E:\\Projects\\context-hub. Local SQLite knowledge graph + shared MCP HTTP endpoint on 127.0.0.1:4717/mcp + human approval queue.".into(),
            scope: Some("context-hub".into()),
            source_agent: Some("antigravity".into()),
            status: Some("active".into()),
            tags: Some(vec!["rust".into(), "tauri".into(), "mcp".into()]),
        })?;

        let dec_glow = self.create_node(CreateNodeInput {
            kind: "decision".into(),
            title: "Use egui + glow instead of wgpu for 2D tools".into(),
            content: "Measured on Windows: eframe default wgpu used 385.9 MB RAM / 14.48 MB exe. Switching to glow dropped it to 115 MB WorkingSet (99 MB Private) / 8.12 MB exe and cut release build time by 39%.".into(),
            scope: Some("global".into()),
            source_agent: Some("antigravity".into()),
            status: Some("active".into()),
            tags: Some(vec!["egui".into(), "glow".into(), "ram".into(), "rule".into()]),
        })?;

        let rule_bin = self.create_node(CreateNodeInput {
            kind: "memory".into(),
            title: "Central built binaries live in E:\\Projects\\built-apps".into(),
            content: "E:\\Projects\\apps holds source repos. All compiled runnable executables are copied into E:\\Projects\\built-apps\\. Shared learnings log lives at E:\\Projects\\LEARNINGS.md.".into(),
            scope: Some("global".into()),
            source_agent: Some("user".into()),
            status: Some("active".into()),
            tags: Some(vec!["workspace".into(), "convention".into()]),
        })?;

        let proposed_w2 = self.create_node(CreateNodeInput {
            kind: "decision".into(),
            title: "Week 2: Add fastembed-rs + sqlite-vec semantic links".into(),
            content: "Optional Cargo feature for local ONNX embeddings so similar memories across Cursor, Claude Code, and Antigravity auto-link via SIMILAR_TO edges with zero API cost.".into(),
            scope: Some("context-hub".into()),
            source_agent: Some("antigravity".into()),
            status: Some("proposed".into()),
            tags: Some(vec!["week2".into(), "embeddings".into()]),
        })?;

        let err_cwd = self.create_node(CreateNodeInput {
            kind: "error".into(),
            title: "Windows sysinfo cannot fetch other process cwd".into(),
            content: "sysinfo skips cwd on Windows without undocumented NT APIs (NtQueryInformationProcess). Solution: infer project from process.cmd() + process.exe() path + user aliases.".into(),
            scope: Some("port-killer".into()),
            source_agent: Some("antigravity".into()),
            status: Some("active".into()),
            tags: Some(vec!["windows".into(), "sysinfo".into()]),
        })?;

        let _ = self.create_edge(CreateEdgeInput {
            src_id: dec_glow.id.clone(),
            dst_id: proj_pk.id.clone(),
            rel: "DECIDED_IN".into(),
            weight: Some(1.0),
            note: Some("Benchmarked on port-killer release build".into()),
        });
        let _ = self.create_edge(CreateEdgeInput {
            src_id: err_cwd.id.clone(),
            dst_id: proj_pk.id.clone(),
            rel: "AFFECTS_FILE".into(),
            weight: Some(1.0),
            note: Some("Handled in src/scanner.rs".into()),
        });
        let _ = self.create_edge(CreateEdgeInput {
            src_id: rule_bin.id.clone(),
            dst_id: proj_pk.id.clone(),
            rel: "RELATED_TO".into(),
            weight: Some(0.9),
            note: Some("Installed output folder".into()),
        });
        let _ = self.create_edge(CreateEdgeInput {
            src_id: rule_bin.id.clone(),
            dst_id: proj_ch.id.clone(),
            rel: "RELATED_TO".into(),
            weight: Some(0.9),
            note: Some("Target output folder".into()),
        });
        let _ = self.create_edge(CreateEdgeInput {
            src_id: proposed_w2.id.clone(),
            dst_id: proj_ch.id.clone(),
            rel: "RELATED_TO".into(),
            weight: Some(0.8),
            note: Some("Queued for approval".into()),
        });

        let _ = self.log_event(
            "antigravity",
            "context_seed",
            "Initialized starter knowledge graph",
            vec![proj_pk.id, proj_ch.id, dec_glow.id],
        );

        Ok(())
    }

    pub fn stats(&self) -> Result<Stats, String> {
        let total_nodes: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM nodes", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let active_nodes: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM nodes WHERE status = 'active'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let proposed_nodes: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM nodes WHERE status = 'proposed'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let total_edges: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM edges", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let total_events: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM agent_events", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        Ok(Stats {
            total_nodes,
            active_nodes,
            proposed_nodes,
            total_edges,
            total_events,
            db_path: self.path.to_string_lossy().into_owned(),
        })
    }

    pub fn list_scopes(&self) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT scope FROM nodes ORDER BY scope ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut out: Vec<String> = rows.filter_map(Result::ok).collect();
        if !out.iter().any(|s| s == "global") {
            out.insert(0, "global".into());
        }
        Ok(out)
    }

    /// Idempotent upsert by deterministic ID (used when syncing real agent sessions & projects).
    pub fn upsert_node_with_id(
        &self,
        id: &str,
        kind: &str,
        title: &str,
        content: &str,
        scope: &str,
        source_agent: &str,
        status: &str,
        tags: &[String],
        updated_at: &str,
    ) -> Result<Node, String> {
        let now = Utc::now().to_rfc3339();
        let tags_json = serde_json::to_string(tags).unwrap_or_else(|_| "[]".into());
        if let Some(existing) = self.get_node(id)? {
            self.conn
                .execute(
                    "UPDATE nodes SET title=?1, content=?2, scope=?3, tags_json=?4, updated_at=?5 WHERE id=?6",
                    params![title, content, scope, tags_json, updated_at, id],
                )
                .map_err(|e| format!("upsert update: {e}"))?;
            Ok(Node {
                id: existing.id,
                kind: existing.kind,
                title: title.to_string(),
                content: content.to_string(),
                scope: scope.to_string(),
                source_agent: existing.source_agent,
                status: existing.status,
                tags: tags.to_vec(),
                created_at: existing.created_at,
                updated_at: updated_at.to_string(),
            })
        } else {
            self.conn
                .execute(
                    "INSERT INTO nodes (id, kind, title, content, scope, source_agent, status, tags_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![id, kind, title, content, scope, source_agent, status, tags_json, now, updated_at],
                )
                .map_err(|e| format!("upsert insert: {e}"))?;
            Ok(Node {
                id: id.to_string(),
                kind: kind.to_string(),
                title: title.to_string(),
                content: content.to_string(),
                scope: scope.to_string(),
                source_agent: source_agent.to_string(),
                status: status.to_string(),
                tags: tags.to_vec(),
                created_at: now,
                updated_at: updated_at.to_string(),
            })
        }
    }

    pub fn create_node(&self, input: CreateNodeInput) -> Result<Node, String> {
        let now = Utc::now().to_rfc3339();
        let node = Node {
            id: Uuid::new_v4().to_string(),
            kind: input.kind.trim().to_lowercase(),
            title: input.title.trim().to_string(),
            content: input.content.trim().to_string(),
            scope: input
                .scope
                .unwrap_or_else(|| "global".into())
                .trim()
                .to_string(),
            source_agent: input
                .source_agent
                .unwrap_or_else(|| "user".into())
                .trim()
                .to_string(),
            status: input
                .status
                .unwrap_or_else(|| "active".into())
                .trim()
                .to_lowercase(),
            tags: input.tags.unwrap_or_default(),
            created_at: now.clone(),
            updated_at: now,
        };
        let tags_json = serde_json::to_string(&node.tags).unwrap_or_else(|_| "[]".into());
        self.conn
            .execute(
                "INSERT INTO nodes (id, kind, title, content, scope, source_agent, status, tags_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    node.id,
                    node.kind,
                    node.title,
                    node.content,
                    node.scope,
                    node.source_agent,
                    node.status,
                    tags_json,
                    node.created_at,
                    node.updated_at
                ],
            )
            .map_err(|e| format!("insert node: {e}"))?;
        Ok(node)
    }

    pub fn get_node(&self, id: &str) -> Result<Option<Node>, String> {
        self.conn
            .query_row(
                "SELECT id, kind, title, content, scope, source_agent, status, tags_json, created_at, updated_at
                 FROM nodes WHERE id = ?1",
                params![id],
                row_to_node,
            )
            .optional()
            .map_err(|e| format!("get node: {e}"))
    }

    pub fn update_node(&self, input: UpdateNodeInput) -> Result<Node, String> {
        let prev = self
            .get_node(&input.id)?
            .ok_or_else(|| format!("node not found: {}", input.id))?;
        let now = Utc::now().to_rfc3339();

        // Save snapshot before mutation for rollback safety
        let prev_json = serde_json::to_string(&prev).unwrap_or_default();
        self.conn
            .execute(
                "INSERT INTO snapshots (id, node_id, prev_json, reason, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    prev.id,
                    prev_json,
                    input.reason.unwrap_or_else(|| "update".into()),
                    now
                ],
            )
            .map_err(|e| format!("save snapshot: {e}"))?;

        let updated = Node {
            id: prev.id,
            kind: input.kind.unwrap_or(prev.kind),
            title: input.title.unwrap_or(prev.title),
            content: input.content.unwrap_or(prev.content),
            scope: input.scope.unwrap_or(prev.scope),
            source_agent: prev.source_agent,
            status: input.status.unwrap_or(prev.status),
            tags: input.tags.unwrap_or(prev.tags),
            created_at: prev.created_at,
            updated_at: now,
        };
        let tags_json = serde_json::to_string(&updated.tags).unwrap_or_else(|_| "[]".into());
        self.conn
            .execute(
                "UPDATE nodes SET kind=?1, title=?2, content=?3, scope=?4, status=?5, tags_json=?6, updated_at=?7
                 WHERE id=?8",
                params![
                    updated.kind,
                    updated.title,
                    updated.content,
                    updated.scope,
                    updated.status,
                    tags_json,
                    updated.updated_at,
                    updated.id
                ],
            )
            .map_err(|e| format!("update node: {e}"))?;
        Ok(updated)
    }

    pub fn delete_node(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM nodes WHERE id = ?1", params![id])
            .map_err(|e| format!("delete node: {e}"))?;
        Ok(())
    }

    pub fn list_snapshots(&self, node_id: &str) -> Result<Vec<Snapshot>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, node_id, prev_json, reason, created_at
                 FROM snapshots WHERE node_id = ?1 ORDER BY created_at DESC LIMIT 20",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![node_id], |r| {
                Ok(Snapshot {
                    id: r.get(0)?,
                    node_id: r.get(1)?,
                    prev_json: r.get(2)?,
                    reason: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn rollback_snapshot(&self, snapshot_id: &str) -> Result<Node, String> {
        let prev_json: String = self
            .conn
            .query_row(
                "SELECT prev_json FROM snapshots WHERE id = ?1",
                params![snapshot_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("snapshot not found: {e}"))?;
        let snap: Node = serde_json::from_str(&prev_json).map_err(|e| e.to_string())?;
        self.update_node(UpdateNodeInput {
            id: snap.id,
            kind: Some(snap.kind),
            title: Some(snap.title),
            content: Some(snap.content),
            scope: Some(snap.scope),
            status: Some(snap.status),
            tags: Some(snap.tags),
            reason: Some("rollback".into()),
        })
    }

    pub fn create_edge(&self, input: CreateEdgeInput) -> Result<Edge, String> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let rel = input.rel.trim().to_uppercase();
        let weight = input.weight.unwrap_or(1.0);
        let note = input.note.unwrap_or_default();

        self.conn
            .execute(
                "INSERT OR IGNORE INTO edges (id, src_id, dst_id, rel, weight, note, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, input.src_id, input.dst_id, rel, weight, note, now],
            )
            .map_err(|e| format!("create edge: {e}"))?;

        let edge = self
            .conn
            .query_row(
                "SELECT id, src_id, dst_id, rel, weight, note, created_at
                 FROM edges WHERE src_id=?1 AND dst_id=?2 AND rel=?3",
                params![input.src_id, input.dst_id, rel],
                row_to_edge,
            )
            .map_err(|e| format!("fetch edge: {e}"))?;
        Ok(edge)
    }

    pub fn delete_edge(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM edges WHERE id = ?1", params![id])
            .map_err(|e| format!("delete edge: {e}"))?;
        Ok(())
    }

    pub fn get_graph(
        &self,
        scope: Option<&str>,
        status: Option<&str>,
        kind: Option<&str>,
    ) -> Result<GraphPayload, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, kind, title, content, scope, source_agent, status, tags_json, created_at, updated_at
                 FROM nodes ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let all_nodes: Vec<Node> = stmt
            .query_map([], row_to_node)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();

        let nodes: Vec<Node> = all_nodes
            .into_iter()
            .filter(|n| scope.is_none_or(|s| s == "all" || n.scope == s))
            .filter(|n| status.is_none_or(|s| s == "all" || n.status == s))
            .filter(|n| kind.is_none_or(|k| k == "all" || n.kind == k))
            .collect();
        let node_ids: HashSet<String> = nodes.iter().map(|n| n.id.clone()).collect();

        let mut e_stmt = self
            .conn
            .prepare(
                "SELECT id, src_id, dst_id, rel, weight, note, created_at FROM edges ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let edges: Vec<Edge> = e_stmt
            .query_map([], row_to_edge)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|e| node_ids.contains(&e.src_id) && node_ids.contains(&e.dst_id))
            .collect();

        Ok(GraphPayload { nodes, edges })
    }

    pub fn search_nodes(
        &self,
        query: &str,
        scope: Option<&str>,
        include_proposed: bool,
        limit: usize,
    ) -> Result<Vec<Node>, String> {
        let q = query.trim();
        let lim = limit.clamp(1, 100) as i64;
        if q.is_empty() {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, kind, title, content, scope, source_agent, status, tags_json, created_at, updated_at
                     FROM nodes ORDER BY updated_at DESC LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![lim], row_to_node)
                .map_err(|e| e.to_string())?;
            return Ok(rows
                .filter_map(Result::ok)
                .filter(|n| include_proposed || n.status == "active")
                .filter(|n| scope.is_none_or(|s| s == "all" || n.scope == s || n.scope == "global"))
                .collect());
        }

        // Escape FTS5 query safely (guard against empty/punctuation-only terms)
        let fts_terms: Vec<String> = q
            .split_whitespace()
            .map(|t| t.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect::<String>())
            .filter(|t| !t.is_empty())
            .map(|t| format!("\"{t}\"*"))
            .collect();
        if fts_terms.is_empty() {
            return Ok(Vec::new());
        }
        let fts_query = fts_terms.join(" OR ");

        let mut stmt = self
            .conn
            .prepare(
                "SELECT n.id, n.kind, n.title, n.content, n.scope, n.source_agent, n.status, n.tags_json, n.created_at, n.updated_at
                 FROM nodes_fts f
                 JOIN nodes n ON n.rowid = f.rowid
                 WHERE nodes_fts MATCH ?1
                 ORDER BY rank LIMIT ?2",
            )
            .map_err(|e| format!("fts prepare: {e}"))?;
        let rows = stmt
            .query_map(params![fts_query, lim * 2], row_to_node)
            .map_err(|e| format!("fts query: {e}"))?;

        Ok(rows
            .filter_map(Result::ok)
            .filter(|n| include_proposed || n.status == "active")
            .filter(|n| scope.is_none_or(|s| s == "all" || n.scope == s || n.scope == "global"))
            .take(limit.clamp(1, 100))
            .collect())
    }

    /// Recursive CTE 1..=3 hop neighborhood traversal on SQLite edges.
    pub fn neighbors(
        &self,
        node_id: &str,
        depth: usize,
        rel_filter: Option<&str>,
    ) -> Result<GraphPayload, String> {
        let max_depth = depth.clamp(1, 3) as i64;
        let rel_norm = rel_filter.map(|r| r.trim().to_uppercase());

        let mut visited: HashSet<String> = HashSet::new();
        visited.insert(node_id.to_string());

        let mut stmt = self
            .conn
            .prepare(
                "WITH RECURSIVE walk(id, lvl) AS (
                    SELECT ?1, 0
                    UNION
                    SELECT CASE WHEN e.src_id = w.id THEN e.dst_id ELSE e.src_id END, w.lvl + 1
                    FROM walk w
                    JOIN edges e ON (e.src_id = w.id OR e.dst_id = w.id)
                    WHERE w.lvl < ?2
                      AND (?3 IS NULL OR e.rel = ?3)
                )
                SELECT DISTINCT id FROM walk",
            )
            .map_err(|e| format!("walk prepare: {e}"))?;

        let ids: Vec<String> = stmt
            .query_map(params![node_id, max_depth, rel_norm], |r| r.get(0))
            .map_err(|e| format!("walk query: {e}"))?
            .filter_map(Result::ok)
            .collect();
        for id in ids {
            visited.insert(id);
        }

        let mut nodes = Vec::new();
        for id in &visited {
            if let Some(n) = self.get_node(id)? {
                nodes.push(n);
            }
        }

        let mut e_stmt = self
            .conn
            .prepare("SELECT id, src_id, dst_id, rel, weight, note, created_at FROM edges")
            .map_err(|e| e.to_string())?;
        let edges: Vec<Edge> = e_stmt
            .query_map([], row_to_edge)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|e| {
                visited.contains(&e.src_id)
                    && visited.contains(&e.dst_id)
                    && rel_norm.as_deref().is_none_or(|r| e.rel == r)
            })
            .collect();

        Ok(GraphPayload { nodes, edges })
    }

    pub fn log_event(
        &self,
        agent: &str,
        tool: &str,
        query_summary: &str,
        node_ids: Vec<String>,
    ) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let ids_json = serde_json::to_string(&node_ids).unwrap_or_else(|_| "[]".into());
        self.conn
            .execute(
                "INSERT INTO agent_events (id, agent, tool, query_summary, node_ids_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    Uuid::new_v4().to_string(),
                    agent,
                    tool,
                    query_summary,
                    ids_json,
                    now
                ],
            )
            .map_err(|e| format!("log event: {e}"))?;
        Ok(())
    }

    pub fn list_events(&self, limit: usize) -> Result<Vec<AgentEvent>, String> {
        let lim = limit.clamp(1, 200) as i64;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, agent, tool, query_summary, node_ids_json, created_at
                 FROM agent_events ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![lim], |r| {
                let ids_json: String = r.get(4)?;
                let node_ids: Vec<String> =
                    serde_json::from_str(&ids_json).unwrap_or_default();
                Ok(AgentEvent {
                    id: r.get(0)?,
                    agent: r.get(1)?,
                    tool: r.get(2)?,
                    query_summary: r.get(3)?,
                    node_ids,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn export_markdown(&self, scope: &str) -> Result<String, String> {
        let g = self.get_graph(None, Some("active"), None)?;
        let nodes: Vec<&Node> = g
            .nodes
            .iter()
            .filter(|n| scope == "all" || n.scope == scope || n.scope == "global")
            .collect();
        let mut md = format!("# Context Hub Export ({scope})\n\n");
        for n in nodes {
            md.push_str(&format!(
                "## [{}] {}\n- Scope: `{}` | Source: `{}` | Tags: {}\n\n{}\n\n",
                n.kind.to_uppercase(),
                n.title,
                n.scope,
                n.source_agent,
                if n.tags.is_empty() {
                    "-".into()
                } else {
                    n.tags.join(", ")
                },
                n.content
            ));
        }
        Ok(md)
    }

    /// Pure-Rust zero-API-cost auto-linker using keyword Jaccard overlap across active nodes.
    /// Creates `SIMILAR_TO` edges when two distinct nodes share strong domain terms.
    pub fn auto_link_graph(&self) -> Result<usize, String> {
        let g = self.get_graph(None, Some("active"), None)?;
        let nodes: Vec<&Node> = g
            .nodes
            .iter()
            .filter(|n| n.kind != "agent")
            .collect();

        let token_sets: Vec<HashSet<String>> = nodes
            .iter()
            .map(|n| extract_keywords(&format!("{} {} {}", n.title, n.tags.join(" "), n.content)))
            .collect();

        let existing_edges: HashSet<(String, String)> = g
            .edges
            .iter()
            .flat_map(|e| {
                [
                    (e.src_id.clone(), e.dst_id.clone()),
                    (e.dst_id.clone(), e.src_id.clone()),
                ]
            })
            .collect();

        let mut added = 0usize;
        for i in 0..nodes.len() {
            if token_sets[i].len() < 3 {
                continue;
            }
            for j in (i + 1)..nodes.len() {
                if token_sets[j].len() < 3 {
                    continue;
                }
                let a = nodes[i];
                let b = nodes[j];
                if existing_edges.contains(&(a.id.clone(), b.id.clone())) {
                    continue;
                }
                // Skip linking two pure project nodes to each other automatically
                if a.kind == "project" && b.kind == "project" {
                    continue;
                }
                let inter = token_sets[i].intersection(&token_sets[j]).count() as f64;
                if inter < 3.0 {
                    continue;
                }
                let union = token_sets[i].union(&token_sets[j]).count() as f64;
                let jaccard = inter / union.max(1.0);
                // Slightly lower threshold when linking across DIFFERENT agents (high-value insight!)
                let min_score = if a.source_agent != b.source_agent {
                    0.18
                } else {
                    0.26
                };
                if jaccard >= min_score {
                    let _ = self.create_edge(CreateEdgeInput {
                        src_id: a.id.clone(),
                        dst_id: b.id.clone(),
                        rel: "SIMILAR_TO".into(),
                        weight: Some(jaccard),
                        note: Some(format!("Auto-linked ({:.0}% keyword overlap)", jaccard * 100.0)),
                    })?;
                    added += 1;
                }
            }
        }

        if added > 0 {
            let _ = self.log_event(
                "context-hub",
                "auto_link_graph",
                &format!("Created {added} cross-agent SIMILAR_TO links"),
                vec![],
            );
        }
        Ok(added)
    }
}

fn extract_keywords(text: &str) -> HashSet<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "with", "this", "that", "from", "into", "your", "have", "will",
        "are", "was", "were", "not", "but", "all", "can", "use", "using", "used", "when", "then",
        "they", "them", "our", "out", "you", "its", "has", "had", "more", "some", "also", "only",
        "just", "very", "here", "there", "which", "what", "where", "how", "why", "agent", "model",
        "tokens", "cost", "cache", "read", "project", "directory", "source", "session", "sessions",
        "users", "aakarsh", "goyal", "appdata", "roaming", "local", "windows", "json", "jsonl",
    ];
    let stop_set: HashSet<&str> = STOP.iter().copied().collect();
    text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() >= 4 && !stop_set.contains(w.as_str()) && !w.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_crud_fts_neighbors_rollback_and_autolink() {
        let tmp = std::env::temp_dir().join(format!("ch_db_test_{}.sqlite", Uuid::new_v4()));
        let db = ContextDb::open_at(tmp.clone()).unwrap();

        let n1 = db
            .create_node(CreateNodeInput {
                kind: "decision".into(),
                title: "Auth middleware refresh rotation".into(),
                content: "Rotate jwt refresh tokens securely using httponly cookies in backend".into(),
                scope: Some("api".into()),
                source_agent: Some("claude-code".into()),
                status: Some("active".into()),
                tags: Some(vec!["auth".into(), "jwt".into()]),
            })
            .unwrap();
        let n2 = db
            .create_node(CreateNodeInput {
                kind: "error".into(),
                title: "Fixed jwt refresh middleware bug".into(),
                content: "Resolved httponly cookies issue during refresh tokens rotation in backend".into(),
                scope: Some("api".into()),
                source_agent: Some("opencode".into()),
                status: Some("active".into()),
                tags: Some(vec!["auth".into(), "jwt".into()]),
            })
            .unwrap();

        // Punctuation-only FTS5 query must not error
        assert!(db.search_nodes("!!! ---", None, true, 10).unwrap().is_empty());
        // Keyword FTS5 search
        let hits = db.search_nodes("httponly", None, true, 10).unwrap();
        assert_eq!(hits.len(), 2);

        // Cross-agent auto-linker creates SIMILAR_TO edge between claude-code and opencode
        let added = db.auto_link_graph().unwrap();
        assert!(added >= 1);

        let nb = db.neighbors(&n1.id, 1, Some("SIMILAR_TO")).unwrap();
        assert!(nb.nodes.iter().any(|n| n.id == n2.id));

        // Update + rollback snapshot
        db.update_node(UpdateNodeInput {
            id: n1.id.clone(),
            kind: None,
            title: Some("Changed title".into()),
            content: None,
            scope: None,
            status: None,
            tags: None,
            reason: Some("test edit".into()),
        })
        .unwrap();
        let snaps = db.list_snapshots(&n1.id).unwrap();
        assert!(!snaps.is_empty());
        let restored = db.rollback_snapshot(&snaps[0].id).unwrap();
        assert_eq!(restored.title, "Auth middleware refresh rotation");

        let _ = fs::remove_file(&tmp);
    }
}

fn row_to_node(r: &rusqlite::Row<'_>) -> rusqlite::Result<Node> {
    let tags_json: String = r.get(7)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    Ok(Node {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        content: r.get(3)?,
        scope: r.get(4)?,
        source_agent: r.get(5)?,
        status: r.get(6)?,
        tags,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn row_to_edge(r: &rusqlite::Row<'_>) -> rusqlite::Result<Edge> {
    Ok(Edge {
        id: r.get(0)?,
        src_id: r.get(1)?,
        dst_id: r.get(2)?,
        rel: r.get(3)?,
        weight: r.get(4)?,
        note: r.get(5)?,
        created_at: r.get(6)?,
    })
}
