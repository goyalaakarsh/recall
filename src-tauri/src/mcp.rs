use crate::db::{ContextDb, CreateEdgeInput, CreateNodeInput};
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

pub const MCP_PORT: u16 = 4717;
pub const MCP_URL: &str = "http://127.0.0.1:4717/mcp";

#[derive(Clone)]
pub struct SharedDb(pub Arc<Mutex<ContextDb>>);

pub async fn start_mcp_server(db: SharedDb) -> Result<(), String> {
    let app = Router::new()
        .route("/health", get(health))
        .route("/mcp", post(handle_mcp))
        .with_state(db);

    let addr = SocketAddr::from(([127, 0, 0, 1], MCP_PORT));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bind {addr}: {e}"))?;
    axum::serve(listener, app)
        .await
        .map_err(|e| format!("serve mcp: {e}"))
}

async fn health(State(db): State<SharedDb>) -> Json<Value> {
    let stats = db.0.lock().ok().and_then(|d| d.stats().ok());
    Json(json!({
        "ok": true,
        "service": "context-hub",
        "mcp_url": MCP_URL,
        "stats": stats
    }))
}

async fn handle_mcp(
    State(db): State<SharedDb>,
    Json(req): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "context-hub", "version": "0.1.0" }
        })),
        "notifications/initialized" => {
            return (StatusCode::ACCEPTED, Json(json!({ "ok": true })));
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools_list()),
        "tools/call" => call_tool(&db, &params),
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    match result {
        Ok(res) => (
            StatusCode::OK,
            Json(json!({ "jsonrpc": "2.0", "id": id, "result": res })),
        ),
        Err((code, msg)) => (
            StatusCode::OK,
            Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": code, "message": msg }
            })),
        ),
    }
}

fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "context_search",
                "description": "Search active memories, decisions, projects, and fixes using SQLite FTS5. Returns concise summaries and node IDs.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Search keywords" },
                        "scope": { "type": "string", "description": "Project name or 'global' or 'all'" },
                        "limit": { "type": "integer", "description": "Max results (default 10)" }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "context_neighbors",
                "description": "Traverse the knowledge graph around a node_id (1 to 3 hops) to fetch connected decisions, errors, files, and projects.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "node_id": { "type": "string" },
                        "depth": { "type": "integer", "description": "1..3 hops (default 1)" },
                        "rel_filter": { "type": "string", "description": "Optional edge relation type filter" }
                    },
                    "required": ["node_id"]
                }
            },
            {
                "name": "context_trace",
                "description": "Trace a topic across active nodes plus their direct connected dots and status history.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "topic": { "type": "string" },
                        "scope": { "type": "string" }
                    },
                    "required": ["topic"]
                }
            },
            {
                "name": "context_propose",
                "description": "Propose a new memory/decision/error node for human approval in the Context Hub staging queue (never auto-overwrites active memory).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": ["memory", "decision", "project", "file", "session", "agent", "error"] },
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "scope": { "type": "string" },
                        "source_agent": { "type": "string" },
                        "tags": { "type": "array", "items": { "type": "string" } },
                        "link_to": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "node_id": { "type": "string" },
                                    "rel": { "type": "string" }
                                },
                                "required": ["node_id", "rel"]
                            }
                        }
                    },
                    "required": ["kind", "title", "content"]
                }
            }
        ]
    })
}

fn call_tool(shared: &SharedDb, params: &Value) -> Result<Value, (i32, String)> {
    let tool = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let agent = args
        .get("source_agent")
        .and_then(Value::as_str)
        .unwrap_or("mcp-client")
        .to_string();

    let db = shared
        .0
        .lock()
        .map_err(|_| (-32000, "database lock poisoned".into()))?;

    let payload = match tool {
        "context_search" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let scope = args.get("scope").and_then(Value::as_str);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
            let nodes = db
                .search_nodes(query, scope, false, limit)
                .map_err(|e| (-32000, e))?;
            let ids: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
            let _ = db.log_event(&agent, "context_search", query, ids);
            json!({ "nodes": nodes })
        }
        "context_neighbors" => {
            let node_id = args.get("node_id").and_then(Value::as_str).unwrap_or("");
            let depth = args.get("depth").and_then(Value::as_u64).unwrap_or(1) as usize;
            let rel = args.get("rel_filter").and_then(Value::as_str);
            let g = db
                .neighbors(node_id, depth, rel)
                .map_err(|e| (-32000, e))?;
            let ids: Vec<String> = g.nodes.iter().map(|n| n.id.clone()).collect();
            let _ = db.log_event(
                &agent,
                "context_neighbors",
                &format!("{node_id} (depth {depth})"),
                ids,
            );
            json!(g)
        }
        "context_trace" => {
            let topic = args.get("topic").and_then(Value::as_str).unwrap_or("");
            let scope = args.get("scope").and_then(Value::as_str);
            let roots = db
                .search_nodes(topic, scope, true, 5)
                .map_err(|e| (-32000, e))?;
            let mut graphs = Vec::new();
            let mut touched = Vec::new();
            for r in &roots {
                touched.push(r.id.clone());
                if let Ok(g) = db.neighbors(&r.id, 1, None) {
                    graphs.push(json!({ "root": r, "connected": g }));
                }
            }
            let _ = db.log_event(&agent, "context_trace", topic, touched);
            json!({ "topic": topic, "traces": graphs })
        }
        "context_propose" => {
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("memory");
            let title = args.get("title").and_then(Value::as_str).unwrap_or("");
            let content = args.get("content").and_then(Value::as_str).unwrap_or("");
            let scope = args.get("scope").and_then(Value::as_str).map(String::from);
            let tags: Vec<String> = args
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();

            let created = db
                .create_node(CreateNodeInput {
                    kind: kind.into(),
                    title: title.into(),
                    content: content.into(),
                    scope,
                    source_agent: Some(agent.clone()),
                    status: Some("proposed".into()),
                    tags: Some(tags),
                })
                .map_err(|e| (-32000, e))?;

            if let Some(links) = args.get("link_to").and_then(Value::as_array) {
                for l in links {
                    if let (Some(dst), Some(rel)) = (
                        l.get("node_id").and_then(Value::as_str),
                        l.get("rel").and_then(Value::as_str),
                    ) {
                        let _ = db.create_edge(CreateEdgeInput {
                            src_id: created.id.clone(),
                            dst_id: dst.into(),
                            rel: rel.into(),
                            weight: Some(1.0),
                            note: Some(format!("Proposed by {agent}")),
                        });
                    }
                }
            }

            let _ = db.log_event(
                &agent,
                "context_propose",
                title,
                vec![created.id.clone()],
            );
            json!({ "status": "queued_for_approval", "node": created })
        }
        other => return Err((-32602, format!("Unknown tool: {other}"))),
    };

    Ok(json!({
        "content": [
            { "type": "text", "text": serde_json::to_string_pretty(&payload).unwrap_or_default() }
        ]
    }))
}
