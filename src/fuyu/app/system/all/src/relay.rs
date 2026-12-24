use std::sync::Arc;

use app_kernel::{Deputies, Did, Kernel, Trail};
use app_system_base::{events::Streams, flow::PerPlugin};
use app_system_relay::{Gate, Noted, Relay, RelayService, Setup};
use fuyu_system_base::Caller;
use fuyu_system_relay::RelayV1;

struct Judge {
    deputies: Deputies,
    trail: Trail,
}

impl Gate for Judge {
    fn by_user(&self, caller: &Caller) -> bool {
        caller.by_user
    }

    fn proxy(&self) -> Option<String> {
        self.deputies.now().map(|id| id.to_string())
    }

    fn taker(&self, agent: &str) -> Option<String> {
        self.deputies.taker(agent).map(|id| id.to_string())
    }

    fn note(&self, plugin: &str, noted: &Noted) {
        let line = match noted {
            Noted::Took { agent, channels } => format!("take {agent} {}", channels.join(",")),
            Noted::TakeRefused { agent, channels } => {
                format!("take-refused {agent} {}", channels.join(","))
            }
            Noted::Proxied {
                channel,
                agent,
                allowed: true,
            } => format!("allow {agent} {channel}"),
            Noted::Proxied {
                channel,
                agent,
                allowed: false,
            } => format!("deny {agent} {channel}"),
            Noted::ProxyRefused { channel, agent } => format!("allow-refused {agent} {channel}"),
            Noted::ReportRefused { agent, plugin } => format!("report-refused {agent} {plugin}"),
        };
        self.trail.note(plugin, Did::Approval, &line);
    }
}

pub fn relay(kernel: &Kernel, setup: Setup) -> Result<Relay, String> {
    let streams = Streams::default();
    let judge = Judge {
        deputies: kernel.deputies(),
        trail: kernel.trail(),
    };
    let relay = Relay::open(setup, Arc::new(streams.clone()), Arc::new(judge))?;
    let service = Arc::new(RelayService {
        relay: relay.clone(),
        streams,
    });
    let (released, rechosen) = (relay.clone(), relay.clone());
    let holders = PerPlugin::default();
    kernel.system(
        "relay",
        move |plugin| released.release(plugin),
        move |ctx| {
            let changed = holders.clone();
            ctx.holders_changed(move || {
                rechosen.rechoose();
                changed.send("", &());
            });
            let (asking, telling, going) = (service.clone(), service.clone(), service.clone());
            ctx.provide::<RelayV1>(service)
                .own(RelayV1::asked(), move |caller, (), out| {
                    asking.asked(caller, out)
                })
                .own(RelayV1::told(), move |caller, (), out| {
                    telling.told(caller, out)
                })
                .own(RelayV1::gone(), move |caller, (), out| {
                    going.gone(caller, out)
                })
                .event(RelayV1::holders(), move |_, (), out| {
                    holders.listen("", out)
                });
            Ok(())
        },
    )?;
    Ok(relay)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use app_system_base::test_dir::TestDir;
    use fuyu_system_relay::{Listen, Vouch};

    use super::*;
    use crate::base_tests::kernel;

    #[test]
    fn who_takes_the_approvals_and_who_answers_for_the_user_is_written_down() {
        let dir = TestDir::new("system-all-relay");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let kernel = kernel(&dir, &runtime);
        let setup = Setup {
            home: dir.path().join("relay"),
            program: std::env::current_exe().expect("this program"),
            bundled: None,
            patience: Duration::from_secs(60),
            grace: Duration::ZERO,
        };
        relay(&kernel, setup).expect("registered");
        let listen = |plugin: &str| {
            let service = kernel.service::<RelayV1>();
            let caller = Caller::of(&Arc::from(plugin));
            let listen = Listen {
                channels: vec!["approval".into()],
                agent: "claudeCode".into(),
            };
            runtime.block_on(service.listen(caller, listen))
        };
        assert!(listen("@a/first").is_err());
        assert!(listen("@a/first").is_err());
        let vouch = Vouch {
            agent: "claudeCode".into(),
            plugin: "@a/first".into(),
        };
        let caller = Caller::of(&Arc::from("@a/list"));
        let may = runtime.block_on(kernel.service::<RelayV1>().vouch(caller, vouch));
        assert!(may.expect("answered"), "nobody takes these hooks yet");
        let judge = Judge {
            deputies: kernel.deputies(),
            trail: kernel.trail(),
        };
        assert_eq!(judge.proxy(), None);
        assert_eq!(judge.taker("claudeCode"), None);
        judge.note(
            "@a/first",
            &Noted::Took {
                agent: "claudeCode".to_owned(),
                channels: vec!["approval".to_owned()],
            },
        );
        let (channel, agent) = ("approval".to_owned(), "claudeCode".to_owned());
        judge.note(
            "@a/first",
            &Noted::Proxied {
                channel,
                agent,
                allowed: true,
            },
        );
        judge.note(
            "@a/list",
            &Noted::ReportRefused {
                agent: "claudeCode".to_owned(),
                plugin: "@a/first".to_owned(),
            },
        );
        let lines = |plugin: &str| {
            let traces = kernel.traces(plugin).into_iter();
            let mut lines: Vec<String> = traces
                .map(|trace| {
                    assert_eq!(trace.did, Did::Approval);
                    trace.what
                })
                .collect();
            lines.sort();
            lines
        };
        assert_eq!(
            lines("@a/first"),
            [
                "allow claudeCode approval",
                "take claudeCode approval",
                "take-refused claudeCode approval"
            ]
        );
        assert_eq!(lines("@a/list"), ["report-refused claudeCode @a/first"]);
        let mut user = Caller::of(&Arc::from("@a/first"));
        assert!(!judge.by_user(&user));
        user.by_user = true;
        assert!(judge.by_user(&user));
    }
}
