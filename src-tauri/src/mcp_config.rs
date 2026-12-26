use crate::mcp::MCP_URL;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct McpClientStatus {
    pub id: String,
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub configured: bool,
    pub patchable: bool,
    pub snippet: String,
}

pub fn list_clients() -> Vec<McpClientStatus> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let appdata = dirs::config_dir().unwrap_or_else(|| home.join("AppData").join("Roaming"));

    let claude_path = appdata.join("Claude").join("claude_desktop_config.json");
    let opencode_path = home.join(".config").join("opencode").join("opencode.json");
    let codex_path = home.join(".codex").join("config.toml");

    vec![
        McpClientStatus {
            id: "claude-desktop".into(),
            name: "Claude Desktop".into(),
            exists: claude_path.exists(),
            configured: is_json_configured(&claude_path, "mcpServers"),
            patchable: true,
            path: claude_path.to_string_lossy().into_owned(),
            snippet: format!(
                r#"{{ "mcpServers": {{ "context-hub": {{ "url": "{MCP_URL}" }} }} }}"#
            ),
        },
        McpClientStatus {
            id: "opencode".into(),
            name: "OpenCode".into(),
            exists: opencode_path.exists(),
            configured: is_json_configured(&opencode_path, "mcp"),
            patchable: true,
            path: opencode_path.to_string_lossy().into_owned(),
            snippet: format!(
                r#"{{ "mcp": {{ "context-hub": {{ "type": "remote", "url": "{MCP_URL}", "enabled": true }} }} }}"#
            ),
        },
        McpClientStatus {
            id: "codex".into(),
            name: "Codex (manual TOML)".into(),
            exists: codex_path.exists(),
            configured: fs::read_to_string(&codex_path)
                .map(|s| s.contains("context-hub"))
                .unwrap_or(false),
            patchable: false,
            path: codex_path.to_string_lossy().into_owned(),
            snippet: format!(
                "[mcp_servers.context-hub]\nurl = \"{MCP_URL}\""
            ),
        },
    ]
}

pub fn patch_client(id: &str) -> Result<String, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let appdata = dirs::config_dir().unwrap_or_else(|| home.join("AppData").join("Roaming"));
    match id {
        "claude-desktop" => {
            let path = appdata.join("Claude").join("claude_desktop_config.json");
            patch_json_file(
                &path,
                "mcpServers",
                json!({ "url": MCP_URL }),
            )
        }
        "opencode" => {
            let path = home.join(".config").join("opencode").join("opencode.json");
            patch_json_file(
                &path,
                "mcp",
                json!({ "type": "remote", "url": MCP_URL, "enabled": true }),
            )
        }
        _ => Err(format!("Client '{id}' uses manual snippet")),
    }
}

pub fn remove_client(id: &str) -> Result<String, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let appdata = dirs::config_dir().unwrap_or_else(|| home.join("AppData").join("Roaming"));
    match id {
        "claude-desktop" => {
            let path = appdata.join("Claude").join("claude_desktop_config.json");
            remove_from_json_file(&path, "mcpServers")
        }
        "opencode" => {
            let path = home.join(".config").join("opencode").join("opencode.json");
            remove_from_json_file(&path, "mcp")
        }
        _ => Err(format!("Client '{id}' uses manual snippet")),
    }
}

fn is_json_configured(path: &Path, top_key: &str) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    v.get(top_key)
        .and_then(|o| o.get("context-hub"))
        .is_some()
}

pub fn patch_json_file(path: &Path, top_key: &str, entry: Value) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
    }
    let mut root = if path.exists() {
        let bak = path.with_extension("json.bak");
        let _ = fs::copy(path, &bak);
        let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        serde_json::from_str::<Value>(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?
    } else {
        json!({})
    };

    let obj = root
        .as_object_mut()
        .ok_or_else(|| "Root JSON is not an object".to_string())?;
    let section = obj
        .entry(top_key.to_string())
        .or_insert_with(|| json!({}));
    let sec_obj = section
        .as_object_mut()
        .ok_or_else(|| format!("'{top_key}' is not a JSON object"))?;
    sec_obj.insert("context-hub".into(), entry);

    let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    fs::write(path, format!("{pretty}\n")).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(format!("Registered context-hub in {} (.bak saved)", path.display()))
}

pub fn remove_from_json_file(path: &Path, top_key: &str) -> Result<String, String> {
    if !path.exists() {
        return Ok("Config file not present".into());
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut root: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if let Some(sec) = root.get_mut(top_key).and_then(Value::as_object_mut) {
        sec.remove("context-hub");
    }
    let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    fs::write(path, format!("{pretty}\n")).map_err(|e| e.to_string())?;
    Ok(format!("Removed context-hub from {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_and_remove_preserves_existing_servers() {
        let dir = std::env::temp_dir().join(format!("ch_mcp_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("opencode.json");
        fs::write(
            &file,
            r#"{ "mcp": { "pencil": { "enabled": true, "type": "local" } } }"#,
        )
        .unwrap();

        patch_json_file(&file, "mcp", json!({ "type": "remote", "url": MCP_URL })).unwrap();
        assert!(is_json_configured(&file, "mcp"));
        assert!(file.with_extension("json.bak").exists());

        remove_from_json_file(&file, "mcp").unwrap();
        assert!(!is_json_configured(&file, "mcp"));
        let after = fs::read_to_string(&file).unwrap();
        assert!(after.contains("pencil"));
        let _ = fs::remove_dir_all(&dir);
    }
}
