use super::*;

impl LocalApi {
    pub(crate) fn mcp_server(&self) -> Option<McpServer> {
        let program = self.runtime.program_path.as_deref()?;
        let cfg = (!self.runtime.paths.primary.is_empty()).then_some(self.runtime.paths.primary.as_str());
        McpServer::for_program(program, cfg, self.dev_lane())
    }

    pub(crate) fn send_http(&self, cx: &mut Cx<Act>, request_id: u64, response: Response) {
        let http = cx.service::<HttpServerV1>();
        cx.send(async move {
            let _ = http
                .respond(
                    Caller::default(),
                    Respond {
                        id: request_id,
                        response,
                    },
                )
                .await;
            Ok(())
        });
    }

    pub(crate) fn send_wait_resolutions(&self, cx: &mut Cx<Act>, resolutions: Vec<WaitResolution>) {
        for item in resolutions {
            self.send_http(cx, item.request_id, ok_response(item.body));
        }
    }

    pub(crate) fn apply_ask_settlement(&mut self, cx: &mut Cx<Act>, settlement: AskSettlement) {
        match settlement {
            AskSettlement::Respond { request_id, outcome } => match outcome {
                Ok(data) => self.send_http(cx, request_id, ok_response(data)),
                Err(error) => self.send_http(cx, request_id, err_response(&error)),
            },
            AskSettlement::ExecuteClipboard {
                request_id,
                entry_id,
                action,
            } => {
                let history = cx.service::<HistoryV1>();
                let allow_read = self.allowed_from(cx).clipboard_read;
                cx.run(
                    async move {
                        clipboard_api::apply_change(history.as_ref(), allow_read, &entry_id, action)
                            .await
                            .map(|val| (200, val))
                            .map_err(|err| (err.status, err.message))
                    },
                    move |outcome| Act::RouteAnswered { request_id, outcome },
                );
            }
        }
    }

    pub(crate) fn sync_island_surfaces(&mut self, cx: &mut Cx<Act>) {
        let activities = self.runtime.activities.list();
        match page::build_activity_trail(&activities, cx) {
            Some(trail) => cx.trail("activity", &trail),
            None => cx.hide_trail("activity"),
        }
        match page::build_activity_banner(&activities) {
            Some(banner) => cx.banner("activity", &banner),
            None => cx.hide_banner("activity"),
        }
        match self.runtime.asks.entries().first() {
            Some(first) => {
                let banner = page::build_ask_banner(first, cx);
                cx.banner("ask", &banner);
            }
            None => cx.hide_banner("ask"),
        }
    }

    pub(crate) fn sync_timer(&mut self, cx: &mut Cx<Act>) {
        let next_act = self.runtime.activities.next_wakeup_ms();
        let next_ask = self.runtime.asks.next_wakeup_ms();
        let wanted = match (next_act, next_ask) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if wanted == self.runtime.scheduled_timer_ms {
            return;
        }
        self.runtime.scheduled_timer_ms = wanted;
        let timer = cx.service::<TimerV1>();
        match wanted {
            Some(target_ms) => {
                let millis = target_ms.saturating_sub(cx.now_ms()).max(1);
                cx.send(async move {
                    let _ = timer
                        .after(
                            Caller::default(),
                            After {
                                id: TIMER_TAG.into(),
                                millis,
                                notice: None,
                            },
                        )
                        .await;
                    Ok(())
                });
            }
            None => {
                cx.send(async move {
                    let _ = timer
                        .cancel(
                            Caller::default(),
                            Cancel {
                                id: TIMER_TAG.into(),
                            },
                        )
                        .await;
                    Ok(())
                });
            }
        }
    }

    pub(crate) fn push_harness_sessions(&self, cx: &mut Cx<Act>) {
        let sessions = self.runtime.external_agents.to_harness_sessions(cx.now_ms());
        let harness = cx.service::<HarnessV1>();
        cx.send(async move {
            let _ = harness.put(Caller::default(), sessions).await;
            Ok(())
        });
    }

    pub(crate) fn persist_config(&self, cx: &mut Cx<Act>) {
        if self.runtime.paths.primary.is_empty() {
            return;
        }
        let fs = cx.service::<FsV1>();
        let paths = self.runtime.paths.clone();
        let cfg = self.runtime.config.clone();
        cx.send(async move {
            let _ = save_config(fs.as_ref(), &paths, &cfg).await;
            Ok(())
        });
    }

    pub(crate) fn spawn_mount(&mut self, cx: &mut Cx<Act>) {
        if self.runtime.paths.primary.is_empty() {
            self.runtime.phase = ListenPhase::Failed(cx.t("notice.noDataFolder").to_owned());
            return;
        }
        self.runtime.phase = ListenPhase::Starting;
        let http = cx.service::<HttpServerV1>();
        let preferred = if self.runtime.config.port == 0 {
            PREFERRED_PORT
        } else {
            self.runtime.config.port
        };
        let old_port = self.runtime.listening_port;
        cx.run(
            async move {
                let mut unmounted = true;
                if let Some(prev) = old_port {
                    unmounted = http
                        .unmount(
                            Caller::default(),
                            Unmount {
                                port: prev,
                                path: MOUNT_PATH.into(),
                            },
                        )
                        .await
                        .is_ok();
                    if prev != preferred {
                        let _ = http.close(Caller::default(), Close { port: prev }).await;
                    }
                }
                let listening = match http.listen(Caller::default(), Listen { port: preferred }).await {
                    Ok(ok) => ok,
                    Err(_) => http
                        .listen(Caller::default(), Listen { port: 0 })
                        .await
                        .map_err(|failure| failure.message)?,
                };
                let fallback = json_http_response(
                    504,
                    &json!({ "ok": false, "error": "The local API did not answer in time." }),
                );
                let mounted = http
                    .mount(
                        Caller::default(),
                        Mount {
                            port: listening.port,
                            path: MOUNT_PATH.into(),
                            hold_ms: MOUNT_HOLD_MS,
                            fallback,
                        },
                    )
                    .await
                    .map_err(|failure| failure.message)?;
                Ok(ServerMount {
                    port: mounted.port,
                    url: mounted.url,
                    host_token: mounted.token,
                    unmounted,
                })
            },
            Act::ServerMounted,
        );
    }

    pub(crate) fn spawn_mcp_inspect(&self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let timer_dyn: Arc<dyn crate::services::Timer> = timer;
        let home = self.runtime.known_dirs.home.clone();
        let server = self.mcp_server();
        cx.run(
            async move {
                mcp_config::inspect_all(fs.as_ref(), Some(timer_dyn), home.as_deref(), server.as_ref())
                    .await
                    .into()
            },
            Act::McpInspected,
        );
    }

    pub(crate) fn copy_text(&self, cx: &mut Cx<Act>, text: String, unrecorded: bool, kind: CopyKind) {
        let clip = cx.service::<ClipboardV1>();
        cx.run(
            async move {
                clip.write(
                    Caller::default(),
                    ClipWrite {
                        content: ClipContent::text(text),
                        unrecorded,
                    },
                )
                .await
                .map_err(|failure| failure.message)
            },
            move |outcome| Act::ClipboardCopied { kind, outcome },
        );
    }
}
