use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSession {
    pub id: String,
    pub agent: String, // "antigravity" | "claude-code" | "opencode" | "codex"
    pub title: String,
    pub project: String,
    pub directory: String,
    pub model: String,
    pub message_count: usize,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cost_usd: f64,
    pub created_at: String,
    pub updated_at: String,
    pub is_live: bool,
    pub source_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentBucket {
    pub agent: String,
    pub sessions: usize,
    pub live: usize,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionsReport {
    pub sessions: Vec<AgentSession>,
    pub agents: Vec<AgentBucket>,
    pub total_sessions: usize,
    pub live_count: usize,
    pub total_tokens: i64,
    pub total_cost_usd: f64,
}

pub fn scan_all_sessions(limit_per_agent: usize) -> SessionsReport {
    let lim = limit_per_agent.clamp(5, 300);
    let mut all = Vec::new();
    let now = Utc::now();

    all.extend(scan_antigravity(lim, now));
    all.extend(scan_claude_code(lim, now));
    all.extend(scan_opencode(lim, now));
    all.extend(scan_codex(lim, now));

    all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

    let mut buckets: BTreeMap<String, AgentBucket> = BTreeMap::new();
    let mut total_tokens = 0i64;
    let mut total_cost = 0.0f64;
    let mut live_count = 0usize;

    for s in &all {
        total_tokens += s.input_tokens + s.output_tokens;
        total_cost += s.cost_usd;
        if s.is_live {
            live_count += 1;
        }
        let b = buckets.entry(s.agent.clone()).or_insert(AgentBucket {
            agent: s.agent.clone(),
            sessions: 0,
            live: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
        });
        b.sessions += 1;
        if s.is_live {
            b.live += 1;
        }
        b.input_tokens += s.input_tokens;
        b.output_tokens += s.output_tokens;
        b.cost_usd += s.cost_usd;
    }

    SessionsReport {
        total_sessions: all.len(),
        live_count,
        total_tokens,
        total_cost_usd: total_cost,
        agents: buckets.into_values().collect(),
        sessions: all,
    }
}

pub fn preview_session(source_path: &str, agent: &str) -> Result<Vec<String>, String> {
    if agent == "opencode" {
        return preview_opencode(source_path);
    }
    let path = Path::new(source_path);
    if !path.exists() {
        return Err("Session file not found".into());
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    let reader = BufReader::new(file);
    let mut snippets = Vec::new();
    for line in reader.lines().take(120).flatten() {
        if snippets.len() >= 10 {
            break;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if let Some(txt) = extract_preview_text(&v, agent) {
                let clean = clean_text(&txt, 260);
                if !clean.is_empty() {
                    snippets.push(clean);
                }
            }
        }
    }
    Ok(snippets)
}

fn preview_opencode(session_id: &str) -> Result<Vec<String>, String> {
    let db_path = home_dir().join(".local").join("share").join("opencode").join("opencode.db");
    if !db_path.exists() {
        return Err("opencode.db not found".into());
    }
    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("open opencode.db: {e}"))?;
    let mut stmt = conn
        .prepare("SELECT data FROM message WHERE session_id = ?1 ORDER BY time_created ASC LIMIT 12")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([session_id], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for raw in rows.flatten() {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            let role = v.get("role").and_then(Value::as_str).unwrap_or("msg");
            let model = v
                .get("modelID")
                .or_else(|| v.get("model").and_then(|m| m.get("modelID")))
                .and_then(Value::as_str)
                .unwrap_or("");
            let summary = if let Some(s) = v.get("summary").and_then(|s| s.get("title")).and_then(Value::as_str) {
                s.to_string()
            } else if !model.is_empty() {
                format!("[{role}] model={model}")
            } else {
                format!("[{role}] message")
            };
            out.push(clean_text(&summary, 220));
        }
    }
    Ok(out)
}

fn scan_antigravity(limit: usize, now: DateTime<Utc>) -> Vec<AgentSession> {
    let brain = home_dir().join(".gemini").join("antigravity").join("brain");
    let Ok(entries) = fs::read_dir(&brain) else {
        return Vec::new();
    };
    let mut candidates: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let log = entry
            .path()
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if let Ok(meta) = fs::metadata(&log) {
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            let id = entry.file_name().to_string_lossy().into_owned();
            candidates.push((mtime, id, log));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.truncate(limit);

    let mut out = Vec::new();
    for (mtime, id, path) in candidates {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        let mut title = format!("Antigravity {}", &id[..id.len().min(8)]);
        let mut got_title = false;
        let mut model = String::new();
        let mut input_tokens = 0i64;
        let mut output_tokens = 0i64;
        let mut cache_read = 0i64;
        let mut count = 0usize;
        let mut created_at = String::new();
        let mut last_at = String::new();

        for line in reader.lines().take(600).flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            count += 1;
            if let Some(ts) = v.get("created_at").and_then(Value::as_str) {
                if created_at.is_empty() {
                    created_at = ts.to_string();
                }
                last_at = ts.to_string();
            }
            if !got_title && v.get("type").and_then(Value::as_str) == Some("USER_INPUT") {
                if let Some(c) = v.get("content").and_then(Value::as_str) {
                    let t = clean_text(c, 96);
                    if !t.is_empty() {
                        title = t;
                        got_title = true;
                    }
                }
            }
            if model.is_empty() {
                if let Some(m) = v.get("model").and_then(Value::as_str) {
                    model = m.to_string();
                }
            }
            input_tokens += v.get("input_tokens").and_then(Value::as_i64).unwrap_or(0);
            output_tokens += v.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
            cache_read += v
                .get("cache_read_tokens")
                .and_then(Value::as_i64)
                .unwrap_or(0);
        }

        let mtime_dt: DateTime<Utc> = mtime.into();
        let updated_at = if !last_at.is_empty() {
            last_at
        } else {
            mtime_dt.to_rfc3339()
        };
        if created_at.is_empty() {
            created_at = updated_at.clone();
        }
        let is_live = (now - mtime_dt).num_seconds() < 300;

        out.push(AgentSession {
            id,
            agent: "antigravity".into(),
            title,
            project: "antigravity".into(),
            directory: brain.to_string_lossy().into_owned(),
            model: if model.is_empty() { "unknown".into() } else { model },
            message_count: count,
            input_tokens,
            output_tokens,
            cache_read_tokens: cache_read,
            cost_usd: 0.0,
            created_at,
            updated_at,
            is_live,
            source_path: path.to_string_lossy().into_owned(),
        });
    }
    out
}

fn scan_claude_code(limit: usize, now: DateTime<Utc>) -> Vec<AgentSession> {
    let root = home_dir().join(".claude").join("projects");
    let Ok(proj_dirs) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut candidates: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    for pd in proj_dirs.flatten() {
        let proj_name = pd.file_name().to_string_lossy().into_owned();
        if let Ok(files) = fs::read_dir(pd.path()) {
            for f in files.flatten() {
                let p = f.path();
                if p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                    if let Ok(meta) = f.metadata() {
                        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                        candidates.push((mtime, proj_name.clone(), p));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.truncate(limit);

    let mut out = Vec::new();
    for (mtime, encoded_proj, path) in candidates {
        let id = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        let project = pretty_claude_project(&encoded_proj);
        let mut title = format!("Claude session {}", &id[..id.len().min(8)]);
        let mut got_title = false;
        let mut model = String::new();
        let mut input_tokens = 0i64;
        let mut output_tokens = 0i64;
        let mut cache_read = 0i64;
        let mut count = 0usize;
        let mut created_at = String::new();
        let mut last_at = String::new();
        let mut cwd = String::new();

        for line in reader.lines().take(400).flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            count += 1;
            if cwd.is_empty() {
                if let Some(c) = v.get("cwd").and_then(Value::as_str) {
                    cwd = c.to_string();
                }
            }
            if let Some(ts) = v.get("timestamp").and_then(Value::as_str) {
                if created_at.is_empty() {
                    created_at = ts.to_string();
                }
                last_at = ts.to_string();
            }
            if !got_title {
                if let Some(t) = extract_preview_text(&v, "claude-code") {
                    let c = clean_text(&t, 96);
                    if !c.is_empty() {
                        title = c;
                        got_title = true;
                    }
                }
            }
            if let Some(msg) = v.get("message") {
                if model.is_empty() {
                    if let Some(m) = msg.get("model").and_then(Value::as_str) {
                        model = m.to_string();
                    }
                }
                if let Some(u) = msg.get("usage") {
                    input_tokens += u.get("input_tokens").and_then(Value::as_i64).unwrap_or(0);
                    output_tokens += u.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
                    cache_read += u
                        .get("cache_read_input_tokens")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                }
            }
        }

        let mtime_dt: DateTime<Utc> = mtime.into();
        let updated_at = if !last_at.is_empty() {
            last_at
        } else {
            mtime_dt.to_rfc3339()
        };
        if created_at.is_empty() {
            created_at = updated_at.clone();
        }
        let is_live = (now - mtime_dt).num_seconds() < 300;
        let final_proj = if !cwd.is_empty() {
            folder_basename(&cwd)
        } else {
            project
        };

        out.push(AgentSession {
            id,
            agent: "claude-code".into(),
            title,
            project: final_proj,
            directory: if cwd.is_empty() { encoded_proj } else { cwd },
            model: if model.is_empty() { "claude".into() } else { model },
            message_count: count,
            input_tokens,
            output_tokens,
            cache_read_tokens: cache_read,
            cost_usd: 0.0,
            created_at,
            updated_at,
            is_live,
            source_path: path.to_string_lossy().into_owned(),
        });
    }
    out
}

fn scan_opencode(limit: usize, now: DateTime<Utc>) -> Vec<AgentSession> {
    let db_path = home_dir()
        .join(".local")
        .join("share")
        .join("opencode")
        .join("opencode.db");
    if !db_path.exists() {
        return Vec::new();
    }
    let Ok(conn) = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, directory, title, model, cost, tokens_input, tokens_output, tokens_cache_read, time_created, time_updated
         FROM session
         ORDER BY time_updated DESC
         LIMIT ?1",
    ) else {
        return Vec::new();
    };
    let rows = match stmt.query_map([limit as i64], |r| {
        let id: String = r.get(0)?;
        let directory: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
        let title: String = r.get::<_, Option<String>>(2)?.unwrap_or_default();
        let model: String = r.get::<_, Option<String>>(3)?.unwrap_or_default();
        let cost: f64 = r.get::<_, Option<f64>>(4)?.unwrap_or(0.0);
        let tin: i64 = r.get::<_, Option<i64>>(5)?.unwrap_or(0);
        let tout: i64 = r.get::<_, Option<i64>>(6)?.unwrap_or(0);
        let tcache: i64 = r.get::<_, Option<i64>>(7)?.unwrap_or(0);
        let tcr: i64 = r.get::<_, Option<i64>>(8)?.unwrap_or(0);
        let tup: i64 = r.get::<_, Option<i64>>(9)?.unwrap_or(0);
        Ok((id, directory, title, model, cost, tin, tout, tcache, tcr, tup))
    }) {
        Ok(it) => it,
        Err(_) => return Vec::new(),
    };

    let mut out = Vec::new();
    for item in rows.flatten() {
        let (id, directory, title, model, cost, tin, tout, tcache, tcr, tup) = item;
        let created_dt = ms_to_dt(tcr);
        let updated_dt = ms_to_dt(tup);
        let is_live = (now - updated_dt).num_seconds() < 300;
        let project = if directory.is_empty() {
            "opencode".into()
        } else {
            folder_basename(&directory)
        };
        out.push(AgentSession {
            id: id.clone(),
            agent: "opencode".into(),
            title: if title.trim().is_empty() {
                format!("OpenCode {}", &id[..id.len().min(8)])
            } else {
                title
            },
            project,
            directory,
            model: if model.is_empty() { "unknown".into() } else { model },
            message_count: 0,
            input_tokens: tin,
            output_tokens: tout,
            cache_read_tokens: tcache,
            cost_usd: cost,
            created_at: created_dt.to_rfc3339(),
            updated_at: updated_dt.to_rfc3339(),
            is_live,
            source_path: id,
        });
    }
    out
}

fn scan_codex(limit: usize, now: DateTime<Utc>) -> Vec<AgentSession> {
    let root = home_dir().join(".codex").join("sessions");
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    collect_jsonl_recursive(&root, &mut candidates, 4);
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.truncate(limit);

    let mut out = Vec::new();
    for (mtime, path) in candidates {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        let mut id = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut cwd = String::new();
        let mut title = format!("Codex {}", &id[..id.len().min(8)]);
        let mut got_title = false;
        let mut created_at = String::new();
        let mut last_at = String::new();
        let mut count = 0usize;

        for line in reader.lines().take(200).flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            count += 1;
            if let Some(ts) = v.get("timestamp").and_then(Value::as_str) {
                if created_at.is_empty() {
                    created_at = ts.to_string();
                }
                last_at = ts.to_string();
            }
            if v.get("type").and_then(Value::as_str) == Some("session_meta") {
                if let Some(payload) = v.get("payload") {
                    if let Some(pid) = payload.get("id").and_then(Value::as_str) {
                        id = pid.to_string();
                    }
                    if let Some(c) = payload.get("cwd").and_then(Value::as_str) {
                        cwd = c.to_string();
                    }
                }
            } else if !got_title {
                if let Some(t) = extract_preview_text(&v, "codex") {
                    let c = clean_text(&t, 96);
                    if !c.is_empty() {
                        title = c;
                        got_title = true;
                    }
                }
            }
        }

        let mtime_dt: DateTime<Utc> = mtime.into();
        let updated_at = if !last_at.is_empty() {
            last_at
        } else {
            mtime_dt.to_rfc3339()
        };
        if created_at.is_empty() {
            created_at = updated_at.clone();
        }
        let is_live = (now - mtime_dt).num_seconds() < 300;
        let project = if cwd.is_empty() {
            "codex".into()
        } else {
            folder_basename(&cwd)
        };

        out.push(AgentSession {
            id,
            agent: "codex".into(),
            title,
            project,
            directory: cwd,
            model: "codex".into(),
            message_count: count,
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cost_usd: 0.0,
            created_at,
            updated_at,
            is_live,
            source_path: path.to_string_lossy().into_owned(),
        });
    }
    out
}

fn collect_jsonl_recursive(dir: &Path, out: &mut Vec<(std::time::SystemTime, PathBuf)>, depth: usize) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_jsonl_recursive(&p, out, depth - 1);
        } else if p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
            if let Ok(meta) = e.metadata() {
                out.push((meta.modified().unwrap_or(std::time::UNIX_EPOCH), p));
            }
        }
    }
}

fn extract_preview_text(v: &Value, agent: &str) -> Option<String> {
    match agent {
        "antigravity" => {
            if v.get("type").and_then(Value::as_str) == Some("USER_INPUT") {
                return v.get("content").and_then(Value::as_str).map(String::from);
            }
            None
        }
        "claude-code" => {
            let role = v.get("message").and_then(|m| m.get("role")).and_then(Value::as_str)?;
            if role != "user" {
                return None;
            }
            let content = v.get("message")?.get("content")?;
            if let Some(s) = content.as_str() {
                return Some(s.to_string());
            }
            if let Some(arr) = content.as_array() {
                for item in arr {
                    if let Some(s) = item.get("text").and_then(Value::as_str) {
                        return Some(s.to_string());
                    }
                }
            }
            None
        }
        "codex" => {
            let payload = v.get("payload")?;
            if payload.get("role").and_then(Value::as_str)? != "user" {
                return None;
            }
            let arr = payload.get("content")?.as_array()?;
            for item in arr {
                if let Some(s) = item.get("text").and_then(Value::as_str) {
                    return Some(s.to_string());
                }
            }
            None
        }
        _ => None,
    }
}

fn clean_text(raw: &str, max_len: usize) -> String {
    let s = raw
        .replace("<USER_REQUEST>", "")
        .replace("</USER_REQUEST>", "")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("<ADDITIONAL_METADATA>"))
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = s.trim();
    if trimmed.chars().count() > max_len {
        let mut out: String = trimmed.chars().take(max_len).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

fn pretty_claude_project(encoded: &str) -> String {
    let parts: Vec<&str> = encoded.split('-').filter(|s| !s.is_empty()).collect();
    if let Some(last) = parts.last() {
        if last.len() <= 24 {
            return (*last).to_string();
        }
    }
    encoded.chars().take(24).collect()
}

fn folder_basename(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

fn ms_to_dt(ms: i64) -> DateTime<Utc> {
    if ms > 10_000_000_000 {
        DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_else(Utc::now)
    } else {
        DateTime::<Utc>::from_timestamp(ms, 0).unwrap_or_else(Utc::now)
    }
}

fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}
