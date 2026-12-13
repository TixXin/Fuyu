use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

use fuyu_base::user_error::UserError;

const MAX_MODELS: usize = 100;
const MAX_MODEL_LENGTH: usize = 200;
const PROBE_TIMEOUT: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Server {
    id: &'static str,
    port: u16,
    list_path: &'static str,
}

const SERVERS: [Server; 2] = [
    Server { id: "ollama", port: 11434, list_path: "/api/tags" },
    Server { id: "lmstudio", port: 1234, list_path: "/v1/models" },
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalServer {
    server: &'static str,
    base_url: String,
    models: Vec<String>,
}

pub async fn detect_local_models() -> Result<Vec<LocalServer>, UserError> {
    detect(SERVERS.to_vec(), PROBE_TIMEOUT).await
}

async fn detect(servers: Vec<Server>, timeout: Duration) -> Result<Vec<LocalServer>, UserError> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(timeout)
        .build()
        .map_err(|error| UserError::new("http.client", "Could not set up the connection.").detail(error))?;
    let probes: Vec<_> = servers.into_iter().map(|server| tokio::spawn(probe(client.clone(), server))).collect();
    let mut found = Vec::new();
    for probe in probes {
        if let Ok(Some(server)) = probe.await {
            found.push(server);
        }
    }
    Ok(found)
}

async fn probe(client: reqwest::Client, server: Server) -> Option<LocalServer> {
    let origin = format!("http://127.0.0.1:{}", server.port);
    let response = client.get(format!("{origin}{}", server.list_path)).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let listed: Value = response.json().await.ok()?;
    Some(LocalServer { server: server.id, base_url: format!("{origin}/v1"), models: model_names(server.id, &listed) })
}

fn model_names(server: &str, listed: &Value) -> Vec<String> {
    let (list, field) = if server == "ollama" { ("models", "name") } else { ("data", "id") };
    let mut names: Vec<String> = Vec::new();
    for entry in listed[list].as_array().into_iter().flatten() {
        let Some(name) = entry[field].as_str().map(str::trim) else { continue };
        if name.is_empty() || name.chars().count() > MAX_MODEL_LENGTH || name.to_ascii_lowercase().contains("embed") || names.iter().any(|seen| seen == name) {
            continue;
        }
        names.push(name.to_owned());
        if names.len() == MAX_MODELS {
            break;
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    fn serve_once(body: &'static str) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut buffer = [0; 1024];
            let _ = stream.read(&mut buffer);
            let reply = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            let _ = stream.write_all(reply.as_bytes());
        });
        port
    }

    fn closed_port() -> u16 {
        TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
    }

    #[test]
    fn both_list_formats_give_chat_model_names_without_embeddings_or_repeats() {
        let ollama = json!({ "models": [{ "name": "qwen3:8b" }, { "name": "nomic-embed-text:latest" }, { "name": " qwen3:8b " }, { "model": "no-name" }, { "name": "" }] });
        assert_eq!(model_names("ollama", &ollama), ["qwen3:8b"]);
        let lmstudio = json!({ "data": [{ "id": "google/gemma-3-12b" }, { "id": "text-embedding-nomic-embed-text-v1.5" }, { "id": "m".repeat(MAX_MODEL_LENGTH + 1) }] });
        assert_eq!(model_names("lmstudio", &lmstudio), ["google/gemma-3-12b"]);
        assert!(model_names("ollama", &json!({ "error": "x" })).is_empty());
        let many = json!({ "data": (0..150).map(|index| json!({ "id": format!("m{index}") })).collect::<Vec<_>>() });
        assert_eq!(model_names("lmstudio", &many).len(), MAX_MODELS);
    }

    #[test]
    fn a_running_server_is_found_and_a_missing_one_is_skipped() {
        let ollama = Server { id: "ollama", port: serve_once(r#"{"models":[{"name":"llama3.2:3b"}]}"#), list_path: "/api/tags" };
        let lmstudio = Server { id: "lmstudio", port: closed_port(), list_path: "/v1/models" };
        let found = tokio::runtime::Runtime::new().unwrap().block_on(detect(vec![ollama, lmstudio], Duration::from_secs(120))).unwrap();
        assert_eq!(found, [LocalServer { server: "ollama", base_url: format!("http://127.0.0.1:{}/v1", ollama.port), models: vec!["llama3.2:3b".into()] }]);
    }

    #[test]
    fn a_server_that_never_answers_is_given_up_on_at_the_timeout() {
        let silent = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = Server { id: "ollama", port: silent.local_addr().unwrap().port(), list_path: "/api/tags" };
        let timeout = Duration::from_millis(300);
        let started = Instant::now();
        let found = tokio::runtime::Runtime::new().unwrap().block_on(detect(vec![server], timeout)).unwrap();
        assert!(found.is_empty(), "{found:?}");
        assert!(started.elapsed() >= timeout, "{:?}", started.elapsed());
        drop(silent);
    }

    #[test]
    fn the_known_servers_use_their_default_ports_and_a_short_probe_timeout() {
        assert_eq!(SERVERS.map(|server| (server.id, server.port)), [("ollama", 11434), ("lmstudio", 1234)]);
        assert_eq!(PROBE_TIMEOUT, Duration::from_millis(900));
    }
}
