use std::sync::Arc;

use fuyu_contracts_island::Open;
use fuyu_contracts_planner::{notes, todos};
use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_plugin::view::{Banner, IconSource, Level, Tone};
use fuyu_system_base::Content;
use fuyu_system_net::http_server::{Request, Response};
use serde_json::{Value, json};

use crate::activities::parse_patch;
use crate::ask::{AskKind, parse_question};
use crate::clipboard_api::{self, ClipboardAction};
use crate::notify;
use crate::plugin_tools::handle_http_call;
use crate::routes::{
    API_VERSION, ApiCall, ApiError, RequestHeaders, check_mounted_request, extract_body, route_parts,
};
use crate::services::{HistoryV1, IslandV1, NotesV1, Timer, TimerV1, TodosV1};
use crate::types::{Act, PreparedChangeMsg};
use crate::LocalApi;

pub(crate) fn json_http_response(status: u16, payload: &Value) -> Response {
    let text = serde_json::to_string(payload)
        .unwrap_or_else(|_| r#"{"ok":false,"error":"Serialization failed."}"#.to_owned());
    Response {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: Some(Content::Text(text)),
    }
}

pub(crate) fn ok_response(data: Value) -> Response {
    json_http_response(200, &json!({ "ok": true, "data": data }))
}

pub(crate) fn err_response(error: &ApiError) -> Response {
    json_http_response(error.status, &json!({ "ok": false, "error": error.message }))
}

fn map_service_failure(failure: Failure) -> (u16, String) {
    let status = match failure.code.as_str() {
        Failure::BAD_PARAMS => 400,
        "denied" => 403,
        Failure::NOT_FOUND => 404,
        "busy" => 409,
        Failure::NOT_READY | Failure::PEER_GONE => 503,
        Failure::TIMEOUT => 504,
        _ => 500,
    };
    (status, failure.message)
}

impl LocalApi {
    pub(crate) fn handle_http_request(&mut self, req: Request, cx: &mut Cx<Act>) {
        if !self.runtime.seen.first_time(req.id) {
            return;
        }
        let headers = RequestHeaders::from_pairs(&req.headers);
        let port = if req.port == 0 {
            self.listening_port()
        } else {
            req.port
        };
        if let Err(error) = check_mounted_request(&headers, &self.runtime.config.token, port) {
            self.send_http(cx, req.id, err_response(&error));
            return;
        }
        let body_bytes = match extract_body(req.body.as_ref()) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.send_http(cx, req.id, err_response(&error));
                return;
            }
        };
        let call = match route_parts(&req.method, &req.path, &req.query, body_bytes) {
            Ok(call) => call,
            Err(error) => {
                self.send_http(cx, req.id, err_response(&error));
                return;
            }
        };
        self.dispatch_call(req.id, call, cx);
    }

    pub(crate) fn dispatch_call(&mut self, request_id: u64, call: ApiCall, cx: &mut Cx<Act>) {
        let allowed = self.allowed_from(cx);
        if call.method == "health" {
            let data = json!({
                "app": "Fuyu",
                "version": env!("CARGO_PKG_VERSION"),
                "apiVersion": API_VERSION,
                "allowWrite": allowed.write,
                "allowNotify": allowed.notify,
                "allowActivities": allowed.activities,
            });
            self.send_http(cx, request_id, ok_response(data));
            return;
        }
        if let Err(error) = self.runtime.features.check(call.method) {
            self.send_http(cx, request_id, err_response(&error));
            return;
        }
        if call.writes && !allowed.write {
            let error = ApiError::new(
                403,
                "Write requests are off. Enable \"Allow changes\" in Fuyu settings > Local API.",
            );
            self.send_http(cx, request_id, err_response(&error));
            return;
        }
        if call.method == "notify" && !allowed.notify {
            let error = ApiError::new(
                403,
                "Messages are off. Enable \"Allow messages\" in Fuyu settings > Local API.",
            );
            self.send_http(cx, request_id, err_response(&error));
            return;
        }
        if call.method.starts_with("activities.") && !allowed.activities {
            let error = ApiError::new(
                403,
                "Live activities are off. Enable \"Allow live activities\" in Fuyu settings > Local API.",
            );
            self.send_http(cx, request_id, err_response(&error));
            return;
        }

        let now_ms = cx.now_ms();
        match call.method {
            "notify" => {
                let notice = match notify::parse(&call.params) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        self.send_http(cx, request_id, err_response(&error));
                        return;
                    }
                };
                let sender_name = match self
                    .runtime
                    .senders
                    .admit(&notice.source, notice.name.as_deref(), now_ms)
                {
                    Ok(name) => name,
                    Err(error) => {
                        self.send_http(cx, request_id, err_response(&error));
                        return;
                    }
                };
                let muted = self.muted_sources.contains(&notice.source);
                if !muted {
                    let body = if notice.body.is_empty() {
                        sender_name
                    } else {
                        format!("{sender_name} · {}", notice.body)
                    };
                    cx.banner(
                        "notice",
                        &Banner {
                            title: notice.title,
                            body,
                            icon: Some(IconSource::Name("bell".into())),
                            tone: Tone::Accent,
                            level: Level::Active,
                            ttl_ms: notice.duration_ms,
                            ..Banner::default()
                        },
                    );
                }
                self.send_http(cx, request_id, ok_response(json!({ "shown": !muted })));
            }
            "activities.list" => {
                self.runtime.activities.expire(now_ms);
                let list = self.runtime.activities.list();
                self.sync_island_surfaces(cx);
                self.sync_timer(cx);
                self.send_http(cx, request_id, ok_response(json!({ "activities": list })));
            }
            "activities.put" => {
                self.runtime.activities.expire(now_ms);
                let id = call.params.get("id").and_then(Value::as_str).unwrap_or_default();
                let raw_activity = call.params.get("activity").unwrap_or(&Value::Null);
                let result = parse_patch(raw_activity)
                    .and_then(|patch| self.runtime.activities.put(id, patch, now_ms));
                match result {
                    Ok((activity, created)) => {
                        let ready = self.runtime.activities.drain_ready(now_ms);
                        self.send_wait_resolutions(cx, ready);
                        self.sync_island_surfaces(cx);
                        self.sync_timer(cx);
                        self.send_http(
                            cx,
                            request_id,
                            ok_response(json!({ "activity": activity, "created": created })),
                        );
                    }
                    Err(error) => self.send_http(cx, request_id, err_response(&error)),
                }
            }
            "activities.remove" => {
                let id = call.params.get("id").and_then(Value::as_str).unwrap_or_default();
                match self.runtime.activities.remove(id) {
                    Ok(removed) => {
                        let ready = self.runtime.activities.drain_ready(now_ms);
                        self.send_wait_resolutions(cx, ready);
                        self.sync_island_surfaces(cx);
                        self.sync_timer(cx);
                        self.send_http(
                            cx,
                            request_id,
                            ok_response(json!({ "removed": true, "state": removed.state })),
                        );
                    }
                    Err(error) => self.send_http(cx, request_id, err_response(&error)),
                }
            }
            "activities.wait" => {
                self.runtime.activities.expire(now_ms);
                let id = call.params.get("id").and_then(Value::as_str).unwrap_or_default();
                let timeout = call.params.get("timeout").and_then(Value::as_u64).unwrap_or(0);
                match self.runtime.activities.begin_wait(request_id, id, timeout, now_ms) {
                    Ok(Some(immediate)) => {
                        self.sync_timer(cx);
                        self.send_http(cx, request_id, ok_response(immediate));
                    }
                    Ok(None) => {
                        self.sync_timer(cx);
                    }
                    Err(error) => self.send_http(cx, request_id, err_response(&error)),
                }
            }
            "ask" => {
                for expired in self.runtime.asks.expire(now_ms) {
                    self.apply_ask_settlement(cx, expired);
                }
                let question = match parse_question(&call.params) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        self.send_http(cx, request_id, err_response(&error));
                        return;
                    }
                };
                match self
                    .runtime
                    .asks
                    .push(request_id, question, AskKind::UserQuestion, now_ms)
                {
                    Ok(_) => {
                        self.sync_island_surfaces(cx);
                        self.sync_timer(cx);
                        let island = cx.service::<IslandV1>();
                        cx.send(async move {
                            let _ = island
                                .open(Caller::default(), Open { page: "main".into() })
                                .await;
                            Ok(())
                        });
                    }
                    Err(error) => self.send_http(cx, request_id, err_response(&error)),
                }
            }
            "agentStatus.report" => {
                let default_name = cx.t("page.title").to_owned();
                match self
                    .runtime
                    .external_agents
                    .report(&call.params, &default_name, now_ms)
                {
                    Ok(status) => {
                        self.push_harness_sessions(cx);
                        let val = serde_json::to_value(status).unwrap_or(Value::Null);
                        self.send_http(cx, request_id, ok_response(val));
                    }
                    Err(error) => self.send_http(cx, request_id, err_response(&error)),
                }
            }
            "agentStatus.clear" => match self.runtime.external_agents.clear_source(&call.params) {
                Ok(result) => {
                    self.push_harness_sessions(cx);
                    self.send_http(cx, request_id, ok_response(result));
                }
                Err(error) => self.send_http(cx, request_id, err_response(&error)),
            },
            "pluginTools.list" | "pluginTools.call" | "pluginTools.cancel" => {
                let tools = self.current_tools();
                match handle_http_call(call.method, &call.params, &tools) {
                    Ok(data) => self.send_http(cx, request_id, ok_response(data)),
                    Err(error) => self.send_http(cx, request_id, err_response(&error)),
                }
            }
            "clipboard.list" => {
                let history = cx.service::<HistoryV1>();
                let timer = cx.service::<TimerV1>();
                let timer_dyn: Arc<dyn Timer> = timer;
                let allow_read = allowed.clipboard_read;
                let limit = call.params.get("limit").and_then(Value::as_u64).unwrap_or(0);
                cx.run(
                    async move {
                        clipboard_api::list_items(history.as_ref(), Some(timer_dyn), allow_read, limit)
                            .await
                            .map(|val| (200, val))
                            .map_err(|err| (err.status, err.message))
                    },
                    move |outcome| Act::RouteAnswered { request_id, outcome },
                );
            }
            "clipboard.change" => {
                let history = cx.service::<HistoryV1>();
                let allow_read = allowed.clipboard_read;
                let params = call.params;
                cx.run(
                    async move {
                        clipboard_api::prepare_change(history.as_ref(), allow_read, &params)
                            .await
                            .map(|prep| PreparedChangeMsg {
                                entry_id: prep.entry_id,
                                action: match prep.action {
                                    ClipboardAction::Copy => "copy".into(),
                                    ClipboardAction::Pin => "pin".into(),
                                    ClipboardAction::Unpin => "unpin".into(),
                                    ClipboardAction::Delete => "delete".into(),
                                },
                                source: prep.source,
                                name: prep.name,
                                summary: prep.summary,
                            })
                            .map_err(|err| (err.status, err.message))
                    },
                    move |outcome| Act::ClipboardPrepared { request_id, outcome },
                );
            }
            "todos.list" | "todos.get" | "todos.days" | "todos.add" | "todos.update" | "todos.remove" => {
                self.dispatch_todos(request_id, call.method, call.params, cx);
            }
            "note.get" | "note.set" => {
                self.dispatch_notes(request_id, call.method, call.params, cx);
            }
            _ => {
                self.send_http(cx, request_id, err_response(&ApiError::new(404, "Unknown path.")));
            }
        }
    }

    fn dispatch_todos(&self, request_id: u64, method: &'static str, params: Value, cx: &mut Cx<Act>) {
        let todos_svc = cx.service::<TodosV1>();
        cx.run(
            async move {
                let parse_err = |err: serde_json::Error| (400_u16, format!("Invalid parameters: {err}"));
                match method {
                    "todos.list" => {
                        let req: todos::List = if params.is_null() {
                            todos::List::default()
                        } else {
                            serde_json::from_value(params).map_err(parse_err)?
                        };
                        todos_svc
                            .list(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                    "todos.get" => {
                        let req: todos::Id = serde_json::from_value(params).map_err(parse_err)?;
                        todos_svc
                            .get(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                    "todos.days" => {
                        let req: todos::Range = if params.is_null() {
                            todos::Range::default()
                        } else {
                            serde_json::from_value(params).map_err(parse_err)?
                        };
                        todos_svc
                            .days(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                    "todos.add" => {
                        let req: todos::Add = serde_json::from_value(params).map_err(parse_err)?;
                        todos_svc
                            .add(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                    "todos.update" => {
                        let req: todos::Update = serde_json::from_value(params).map_err(parse_err)?;
                        todos_svc
                            .update(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                    _ => {
                        let req: todos::Id = serde_json::from_value(params).map_err(parse_err)?;
                        todos_svc
                            .remove(Caller::default(), req)
                            .await
                            .map(|()| (200, json!({ "removed": true })))
                            .map_err(map_service_failure)
                    }
                }
            },
            move |outcome| Act::RouteAnswered { request_id, outcome },
        );
    }

    fn dispatch_notes(&self, request_id: u64, method: &'static str, params: Value, cx: &mut Cx<Act>) {
        let notes_svc = cx.service::<NotesV1>();
        cx.run(
            async move {
                let parse_err = |err: serde_json::Error| (400_u16, format!("Invalid parameters: {err}"));
                match method {
                    "note.get" => {
                        let req: notes::Ask = if params.is_null() {
                            notes::Ask::default()
                        } else {
                            serde_json::from_value(params).map_err(parse_err)?
                        };
                        notes_svc
                            .get(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                    _ => {
                        let req: notes::Write = serde_json::from_value(params).map_err(parse_err)?;
                        notes_svc
                            .set(Caller::default(), req)
                            .await
                            .map(|val| (200, val))
                            .map_err(map_service_failure)
                    }
                }
            },
            move |outcome| Act::RouteAnswered { request_id, outcome },
        );
    }
}
