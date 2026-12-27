mod db;
mod mcp;
mod mcp_config;
mod sessions;
mod window_state;

use db::{
    AgentEvent, ContextDb, CreateEdgeInput, CreateNodeInput, Edge, GraphPayload, Node, Snapshot,
    Stats, UpdateNodeInput,
};
use mcp::{SharedDb, MCP_URL};
use mcp_config::McpClientStatus;
use sessions::{AgentSession, SessionsReport};
use std::sync::{Arc, Mutex};
use tauri::State;

async fn bg<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("worker error: {e}"))
}

async fn bg_res<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("worker error: {e}"))?
}

#[tauri::command]
async fn auto_link_graph(state: State<'_, SharedDb>) -> Result<usize, String> {
    let db = state.0.clone();
    bg_res(move || {
        db.lock()
            .map_err(|_| "lock poisoned".to_string())?
            .auto_link_graph()
    })
    .await
}

#[tauri::command]
async fn list_mcp_clients() -> Result<Vec<McpClientStatus>, String> {
    bg(mcp_config::list_clients).await
}

#[tauri::command]
async fn patch_mcp_client(id: String) -> Result<String, String> {
    bg_res(move || mcp_config::patch_client(&id)).await
}

#[tauri::command]
async fn remove_mcp_client(id: String) -> Result<String, String> {
    bg_res(move || mcp_config::remove_client(&id)).await
}

#[tauri::command]
async fn scan_sessions(limit_per_agent: Option<usize>) -> Result<SessionsReport, String> {
    let limit = limit_per_agent.unwrap_or(60);
    bg(move || sessions::scan_all_sessions(limit)).await
}

#[tauri::command]
async fn get_session_preview(source_path: String, agent: String) -> Result<Vec<String>, String> {
    bg_res(move || sessions::preview_session(&source_path, &agent)).await
}

#[tauri::command]
async fn sync_sessions_to_graph(
    state: State<'_, SharedDb>,
    limit_per_agent: Option<usize>,
) -> Result<serde_json::Value, String> {
    let shared = state.0.clone();
    let limit = limit_per_agent.unwrap_or(15);
    bg_res(move || {
        let report = sessions::scan_all_sessions(limit);
        let db = shared.lock().map_err(|_| "lock poisoned".to_string())?;
        let mut synced_sessions = 0usize;
        let mut synced_projects = 0usize;
        let mut seen_projects = std::collections::HashSet::new();

        for s in &report.sessions {
            let proj_id = format!("project:{}", s.project.to_lowercase());
            if seen_projects.insert(proj_id.clone()) {
                let _ = db.upsert_node_with_id(
                    &proj_id,
                    "project",
                    &s.project,
                    &format!(
                        "Workspace/project discovered from agent sessions.\nDirectory: {}",
                        s.directory
                    ),
                    &s.project,
                    &s.agent,
                    "active",
                    &["auto-synced".to_string(), "project".to_string()],
                    &s.updated_at,
                );
                synced_projects += 1;
            }

            let agent_id = format!("agent:{}", s.agent);
            let _ = db.upsert_node_with_id(
                &agent_id,
                "agent",
                &s.agent,
                &format!("Local AI coding agent discovered on this PC: {}", s.agent),
                "global",
                &s.agent,
                "active",
                &["agent".to_string()],
                &s.updated_at,
            );

            let sess_id = format!("session:{}:{}", s.agent, s.id);
            let content = format!(
                "Agent: {}\nModel: {}\nProject: {}\nDirectory: {}\nTokens: {} in / {} out (cache read {})\nCost: ${:.4}\nSource: {}",
                s.agent,
                s.model,
                s.project,
                s.directory,
                s.input_tokens,
                s.output_tokens,
                s.cache_read_tokens,
                s.cost_usd,
                s.source_path
            );
            let _ = db.upsert_node_with_id(
                &sess_id,
                "session",
                &s.title,
                &content,
                &s.project,
                &s.agent,
                "active",
                &[s.agent.clone(), s.model.clone(), "session".to_string()],
                &s.updated_at,
            );
            let _ = db.create_edge(CreateEdgeInput {
                src_id: sess_id.clone(),
                dst_id: proj_id,
                rel: "RELATED_TO".into(),
                weight: Some(1.0),
                note: Some("Session project".into()),
            });
            let _ = db.create_edge(CreateEdgeInput {
                src_id: sess_id,
                dst_id: agent_id,
                rel: "USED_BY_AGENT".into(),
                weight: Some(1.0),
                note: Some("Session agent".into()),
            });
            synced_sessions += 1;
        }

        let _ = db.log_event(
            "context-hub",
            "sync_sessions_to_graph",
            &format!("Synced {synced_sessions} sessions across {synced_projects} projects"),
            vec![],
        );

        Ok(serde_json::json!({
            "synced_sessions": synced_sessions,
            "synced_projects": synced_projects
        }))
    })
    .await
}

#[tauri::command]
async fn promote_session_to_memory(
    state: State<'_, SharedDb>,
    session: AgentSession,
    kind: String,
    title: String,
    content: String,
) -> Result<Node, String> {
    let shared = state.0.clone();
    bg_res(move || {
        let db = shared.lock().map_err(|_| "lock poisoned".to_string())?;
        let proj_id = format!("project:{}", session.project.to_lowercase());
        let _ = db.upsert_node_with_id(
            &proj_id,
            "project",
            &session.project,
            &format!("Directory: {}", session.directory),
            &session.project,
            &session.agent,
            "active",
            &["project".to_string()],
            &session.updated_at,
        );

        let sess_id = format!("session:{}:{}", session.agent, session.id);
        let _ = db.upsert_node_with_id(
            &sess_id,
            "session",
            &session.title,
            &format!(
                "Agent: {} | Model: {} | Tokens: {} in / {} out | Cost: ${:.4}\nDirectory: {}",
                session.agent,
                session.model,
                session.input_tokens,
                session.output_tokens,
                session.cost_usd,
                session.directory
            ),
            &session.project,
            &session.agent,
            "active",
            &[session.agent.clone(), "session".to_string()],
            &session.updated_at,
        );

        let node = db.create_node(CreateNodeInput {
            kind,
            title,
            content,
            scope: Some(session.project.clone()),
            source_agent: Some(session.agent.clone()),
            status: Some("active".into()),
            tags: Some(vec![session.agent.clone(), "promoted".into()]),
        })?;

        let _ = db.create_edge(CreateEdgeInput {
            src_id: node.id.clone(),
            dst_id: sess_id,
            rel: "CREATED_IN_SESSION".into(),
            weight: Some(1.0),
            note: Some("Promoted from Sessions Monitor".into()),
        });
        let _ = db.create_edge(CreateEdgeInput {
            src_id: node.id.clone(),
            dst_id: proj_id,
            rel: "RELATED_TO".into(),
            weight: Some(1.0),
            note: Some("Session project".into()),
        });
        let _ = db.log_event(
            &session.agent,
            "promote_session_to_memory",
            &node.title,
            vec![node.id.clone()],
        );
        Ok(node)
    })
    .await
}

#[tauri::command]
async fn list_scopes(state: State<'_, SharedDb>) -> Result<Vec<String>, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .list_scopes()
    })
    .await
}

#[tauri::command]
async fn get_stats(state: State<'_, SharedDb>) -> Result<Stats, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .stats()
    })
    .await
}

#[tauri::command]
fn get_mcp_info() -> serde_json::Value {
    serde_json::json!({
        "url": MCP_URL,
        "claude_snippet": serde_json::json!({
            "mcpServers": {
                "context-hub": {
                    "url": MCP_URL
                }
            }
        })
    })
}

#[tauri::command]
async fn get_graph(
    state: State<'_, SharedDb>,
    scope: Option<String>,
    status: Option<String>,
    kind: Option<String>,
) -> Result<GraphPayload, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .get_graph(scope.as_deref(), status.as_deref(), kind.as_deref())
    })
    .await
}

#[tauri::command]
async fn search_nodes(
    state: State<'_, SharedDb>,
    query: String,
    scope: Option<String>,
    include_proposed: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<Node>, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .search_nodes(
                &query,
                scope.as_deref(),
                include_proposed.unwrap_or(true),
                limit.unwrap_or(50),
            )
    })
    .await
}

#[tauri::command]
async fn get_neighbors(
    state: State<'_, SharedDb>,
    node_id: String,
    depth: Option<usize>,
    rel_filter: Option<String>,
) -> Result<GraphPayload, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .neighbors(&node_id, depth.unwrap_or(1), rel_filter.as_deref())
    })
    .await
}

#[tauri::command]
async fn create_node(state: State<'_, SharedDb>, input: CreateNodeInput) -> Result<Node, String> {
    let shared = state.0.clone();
    bg_res(move || {
        let db = shared.lock().map_err(|_| "lock poisoned".to_string())?;
        let node = db.create_node(input)?;
        let _ = db.log_event("user", "create_node", &node.title, vec![node.id.clone()]);
        Ok(node)
    })
    .await
}

#[tauri::command]
async fn update_node(state: State<'_, SharedDb>, input: UpdateNodeInput) -> Result<Node, String> {
    let shared = state.0.clone();
    bg_res(move || {
        let db = shared.lock().map_err(|_| "lock poisoned".to_string())?;
        let node = db.update_node(input)?;
        let _ = db.log_event("user", "update_node", &node.title, vec![node.id.clone()]);
        Ok(node)
    })
    .await
}

#[tauri::command]
async fn delete_node(state: State<'_, SharedDb>, id: String) -> Result<(), String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .delete_node(&id)
    })
    .await
}

#[tauri::command]
async fn create_edge(state: State<'_, SharedDb>, input: CreateEdgeInput) -> Result<Edge, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .create_edge(input)
    })
    .await
}

#[tauri::command]
async fn delete_edge(state: State<'_, SharedDb>, id: String) -> Result<(), String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .delete_edge(&id)
    })
    .await
}

#[tauri::command]
async fn list_snapshots(
    state: State<'_, SharedDb>,
    node_id: String,
) -> Result<Vec<Snapshot>, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .list_snapshots(&node_id)
    })
    .await
}

#[tauri::command]
async fn rollback_snapshot(
    state: State<'_, SharedDb>,
    snapshot_id: String,
) -> Result<Node, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .rollback_snapshot(&snapshot_id)
    })
    .await
}

#[tauri::command]
async fn list_events(
    state: State<'_, SharedDb>,
    limit: Option<usize>,
) -> Result<Vec<AgentEvent>, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .list_events(limit.unwrap_or(100))
    })
    .await
}

#[tauri::command]
async fn export_markdown(state: State<'_, SharedDb>, scope: String) -> Result<String, String> {
    let shared = state.0.clone();
    bg_res(move || {
        shared
            .lock()
            .map_err(|_| "lock poisoned".to_string())?
            .export_markdown(&scope)
    })
    .await
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let mut cmd = std::process::Command::new("rundll32");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(["url.dll,FileProtocolHandler", url.trim()])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = ContextDb::open_default().expect("failed to open Context Hub SQLite DB");
    let shared = SharedDb(Arc::new(Mutex::new(db)));
    let server_db = shared.clone();

    // Start local shared MCP Streamable HTTP server in background
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        if let Err(err) = rt.block_on(mcp::start_mcp_server(server_db)) {
            eprintln!("[context-hub] MCP server error: {err}");
        }
    });

    tauri::Builder::default()
        .setup(|app| {
            window_state::init(app);
            Ok(())
        })
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            open_url,
            auto_link_graph,
            list_mcp_clients,
            patch_mcp_client,
            remove_mcp_client,
            scan_sessions,
            get_session_preview,
            sync_sessions_to_graph,
            promote_session_to_memory,
            list_scopes,
            get_stats,
            get_mcp_info,
            get_graph,
            search_nodes,
            get_neighbors,
            create_node,
            update_node,
            delete_node,
            create_edge,
            delete_edge,
            list_snapshots,
            rollback_snapshot,
            list_events,
            export_markdown
        ])
        .run(tauri::generate_context!())
        .expect("error while running Context Hub");
}
