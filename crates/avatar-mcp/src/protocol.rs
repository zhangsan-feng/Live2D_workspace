use serde_json::{Value, json};

pub fn handle(request: Value) -> Option<Value> {
    let id = request.get("id")?.clone(); // notifications have no response
    let method = request["method"].as_str().unwrap_or_default();
    let params = &request["params"];
    let result = match method {
        "initialize" => {
            let requested = params["protocolVersion"].as_str().unwrap_or("2024-11-05");
            let version = match requested {
                "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => requested,
                _ => "2025-11-25",
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"avatar-mcp","version":"0.1.0"}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":super::core::tools()}),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match super::external::forward(name, args) {
                Ok(v) => json!({"content":[{"type":"text","text":v.to_string()}],"isError":false}),
                Err(e) => json!({"content":[{"type":"text","text":e}],"isError":true}),
            }
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_tools_and_ignores_notifications() {
        let result = handle(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).unwrap();
        let tools = result["result"]["tools"].as_array().unwrap();
        for name in [
            "scene_get",
            "pose_submit",
            "parameter_undo",
            "parameter_redo",
            "tracking_calibrate",
            "motion_set",
        ] {
            assert!(
                tools.iter().any(|tool| tool["name"] == name),
                "missing {name}"
            );
        }
        assert!(handle(json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    }
}
