use avatar_pipeline::AppController;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    process::ExitCode,
    time::Duration,
};

const MAX_MESSAGE: u64 = 1024 * 1024;

fn config() -> Result<(String, SocketAddrV4), String> {
    let token =
        std::env::var("LIVE2D_MCP_TOKEN").map_err(|_| "LIVE2D_MCP_TOKEN is not configured")?;
    if token.len() < 16 {
        return Err("LIVE2D_MCP_TOKEN must contain at least 16 characters".into());
    }
    let port = std::env::var("LIVE2D_MCP_PORT")
        .unwrap_or_else(|_| "32127".into())
        .parse::<u16>()
        .map_err(|_| "Invalid LIVE2D_MCP_PORT")?;
    if port == 0 {
        return Err("Invalid LIVE2D_MCP_PORT".into());
    }
    Ok((token, SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)))
}

fn read_message(reader: impl Read) -> Result<Value, String> {
    let mut line = String::new();
    let n = BufReader::new(reader.take(MAX_MESSAGE + 1))
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    if n == 0 || n as u64 > MAX_MESSAGE || !line.ends_with('\n') {
        return Err("Invalid message length/framing".into());
    }
    serde_json::from_str(&line).map_err(|e| e.to_string())
}
fn write_message(mut writer: impl Write, value: &Value) -> Result<(), String> {
    serde_json::to_writer(&mut writer, value).map_err(|e| e.to_string())?;
    writer.write_all(b"\n").map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())
}
fn timeouts(stream: &TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))
}

/// Disabled by default. Only loopback and an explicit shared token may control the desktop.
pub fn start_bridge(controller: AppController) {
    if std::env::var_os("LIVE2D_MCP_TOKEN").is_none() {
        return;
    }
    let (token, addr) = match config() {
        Ok(v) => v,
        Err(e) => {
            log::warn!("MCP bridge disabled: {e}");
            return;
        }
    };
    let listener = match TcpListener::bind(addr) {
        Ok(v) => v,
        Err(e) => {
            log::error!("MCP bridge bind failed: {e}");
            return;
        }
    };
    log::info!("MCP bridge listening on {addr}");
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let Ok(mut stream) = connection else {
                continue;
            };
            if timeouts(&stream).is_err() {
                continue;
            }
            let result = read_message(&stream).and_then(|request| {
                if request["token"].as_str() != Some(token.as_str()) {
                    return Err("Unauthorized".into());
                }
                let name = request["name"].as_str().ok_or("Missing tool name")?;
                super::core::dispatch(&controller, name, request["arguments"].clone())
            });
            let response = match result {
                Ok(v) => json!({"result":v}),
                Err(e) => json!({"error":e}),
            };
            let _ = write_message(&mut stream, &response);
        }
    });
}

pub(crate) fn forward(name: &str, arguments: Value) -> Result<Value, String> {
    let (token, addr) = config()?;
    let mut stream = TcpStream::connect_timeout(&addr.into(), Duration::from_secs(2))
        .map_err(|e| format!("Desktop bridge unavailable: {e}"))?;
    timeouts(&stream).map_err(|e| e.to_string())?;
    write_message(
        &mut stream,
        &json!({"token":token,"name":name,"arguments":arguments}),
    )?;
    let response = read_message(&stream)?;
    if let Some(e) = response["error"].as_str() {
        Err(e.into())
    } else {
        Ok(response["result"].clone())
    }
}

pub fn run_stdio() -> ExitCode {
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    let mut reader = stdin.lock();
    loop {
        let mut line = String::new();
        let n = match reader.by_ref().take(MAX_MESSAGE + 1).read_line(&mut line) {
            Ok(n) => n,
            Err(_) => return ExitCode::FAILURE,
        };
        if n == 0 {
            return ExitCode::SUCCESS;
        }
        if n as u64 > MAX_MESSAGE {
            return ExitCode::FAILURE;
        }
        let response = match serde_json::from_str(&line) {
            Ok(request) => super::protocol::handle(request),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(response) = response {
            if write_message(&mut stdout, &response).is_err() {
                return ExitCode::FAILURE;
            }
        }
    }
}
