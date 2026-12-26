use fuyu_plugin::view::{Control, Field, Opt, Section, Tone, form};
use fuyu_plugin::{Env, Node};

use crate::model::{
    CopyFormat, ErrorInfo, FailureReason, Missing, bucket_valid, format_clock, missing_of,
    object_key, parse_endpoint, public_base_valid,
};
use crate::{Act, ImageHost};

pub fn failure_text(error: &ErrorInfo, env: &Env) -> String {
    match error.reason {
        FailureReason::Auth => env.t("error.auth").to_owned(),
        FailureReason::Clock => env.t("error.clock").to_owned(),
        FailureReason::Bucket => env.t("error.bucket").to_owned(),
        FailureReason::Blocked => env.t("error.blocked").to_owned(),
        FailureReason::Timeout => env.t("error.timeout").to_owned(),
        FailureReason::Network => env.t("error.network").to_owned(),
        FailureReason::File => env.t("error.file").to_owned(),
        FailureReason::TooLarge => env.t("error.tooLarge").to_owned(),
        FailureReason::Secrets => env.t("error.secrets").to_owned(),
        FailureReason::Setup => env.t("error.setup").to_owned(),
        FailureReason::Server => match &error.code {
            Some(code) => env.tf("error.serverCode", &[("status", &error.status), ("code", code)]),
            None => env.tf("error.server", &[("status", &error.status)]),
        },
    }
}

fn missing_label(item: Missing, env: &Env) -> &str {
    match item {
        Missing::Endpoint => env.t("status.missingEndpoint"),
        Missing::Bucket => env.t("status.missingBucket"),
        Missing::Keys => env.t("status.missingKeys"),
    }
}

fn to_local_ms(utc_ms: u64, env: &Env) -> u64 {
    let offset = env.local_ms() as i128 - env.now_ms() as i128;
    let shifted = utc_ms as i128 + offset;
    u64::try_from(shifted.max(0)).unwrap_or(utc_ms)
}

fn field_with_help(key: &str, title: &str, help: String, control: Control) -> Field {
    Field { help, ..Field::new(key, title, control) }
}

fn status_section(host: &ImageHost, missing: &[Missing], env: &Env) -> Section {
    let mut rows = Vec::new();
    let (summary, tone) = if missing.is_empty() {
        (env.t("status.ready").to_owned(), Tone::Good)
    } else {
        let items = missing
            .iter()
            .map(|&item| missing_label(item, env))
            .collect::<Vec<_>>()
            .join(" · ");
        (env.tf("status.missing", &[("items", &items)]), Tone::Warn)
    };
    rows.push(Field::new("status", env.t("status.title"), Control::Status { text: summary, tone }));

    if let Some(last) = &host.last {
        let clock = format_clock(to_local_ms(last.at, env));
        let label = env.tf(if last.test { "status.lastTest" } else { "status.lastUpload" }, &[("clock", &clock)]);
        let text = format!("{label}\n{}", last.url);
        rows.push(Field::new("last", env.t("status.lastTitle"), Control::Status { text, tone: Tone::Plain }));
        rows.push(Field::new(
            "copyLast",
            env.t("status.copyLastTitle"),
            Control::Button { label: env.t("status.copyLast").to_owned() },
        ));
    }

    if let Some(notice) = &host.ui.notice {
        rows.push(Field::new(
            "notice",
            env.t("status.noticeTitle"),
            Control::Status {
                text: notice.text.clone(),
                tone: if notice.bad { Tone::Warn } else { Tone::Good },
            },
        ));
    }

    if let Some(error) = &host.ui.error {
        rows.push(Field::new(
            "error",
            env.t("status.errorTitle"),
            Control::Status { text: failure_text(error, env), tone: Tone::Danger },
        ));
    }

    Section { title: env.t("status.title").to_owned(), hint: String::new(), rows }
}

fn storage_section(host: &ImageHost, env: &Env) -> Section {
    let config = &host.config;
    let mut rows = vec![field_with_help(
        "endpoint",
        env.t("storage.endpoint"),
        env.t("storage.endpointHint").to_owned(),
        Control::Text { value: config.endpoint.clone(), placeholder: "https://...".to_owned() },
    )];
    if !config.endpoint.is_empty() && parse_endpoint(&config.endpoint).is_none() {
        rows.push(Field::new(
            "endpointWarn",
            env.t("storage.warning"),
            Control::Status { text: env.t("storage.endpointBad").to_owned(), tone: Tone::Danger },
        ));
    }

    rows.push(Field::new(
        "bucket",
        env.t("storage.bucket"),
        Control::Text {
            value: config.bucket.clone(),
            placeholder: env.t("storage.bucketPlaceholder").to_owned(),
        },
    ));
    if !config.bucket.is_empty() && !bucket_valid(&config.bucket) {
        rows.push(Field::new(
            "bucketWarn",
            env.t("storage.warning"),
            Control::Status { text: env.t("storage.bucketBad").to_owned(), tone: Tone::Danger },
        ));
    }

    rows.push(field_with_help(
        "region",
        env.t("storage.region"),
        env.t("storage.regionHint").to_owned(),
        Control::Text { value: config.region.clone(), placeholder: "auto".to_owned() },
    ));

    rows.push(field_with_help(
        "pathStyle",
        env.t("storage.pathStyle"),
        env.t("storage.pathStyleHint").to_owned(),
        Control::Toggle(config.path_style),
    ));

    Section {
        title: env.t("storage.title").to_owned(),
        hint: env.t("storage.hint").to_owned(),
        rows,
    }
}

fn keys_section(host: &ImageHost, env: &Env) -> Section {
    let keys = host.ui.keys;
    let key_row = |key: &str, title: &str, saved: bool| {
        let help = env.t(if saved { "keys.saved" } else { "keys.notSaved" }).to_owned();
        let placeholder = env.t(if saved { "keys.placeholderSaved" } else { "keys.placeholder" }).to_owned();
        field_with_help(key, title, help, Control::Secret { kept: saved, placeholder })
    };

    let mut clear = Field::new(
        "clearKeys",
        env.t("keys.clearTitle"),
        Control::Button { label: env.t("keys.clear").to_owned() },
    );
    if !keys.any() {
        clear.disabled = env.t("keys.clearDisabled").to_owned();
    }

    let hint = env.t(if env.system() == "macos" { "keys.hintMac" } else { "keys.hintWin" }).to_owned();
    Section {
        title: env.t("keys.title").to_owned(),
        hint,
        rows: vec![
            key_row("accessKeyId", env.t("keys.accessKeyId"), keys.access_key_id),
            key_row("secretAccessKey", env.t("keys.secretAccessKey"), keys.secret_access_key),
            clear,
        ],
    }
}

fn link_section(host: &ImageHost, env: &Env) -> Section {
    let config = &host.config;
    let example = object_key(&config.prefix, env.local_ms(), "a1b2c3");
    let mut rows = vec![field_with_help(
        "prefix",
        env.t("link.prefix"),
        env.tf("link.prefixHint", &[("example", &example)]),
        Control::Text { value: config.prefix.clone(), placeholder: "fuyu/".to_owned() },
    )];

    rows.push(field_with_help(
        "publicBase",
        env.t("link.publicBase"),
        env.t("link.publicBaseHint").to_owned(),
        Control::Text { value: config.public_base.clone(), placeholder: "https://...".to_owned() },
    ));
    if !public_base_valid(&config.public_base) {
        rows.push(Field::new(
            "publicBaseWarn",
            env.t("storage.warning"),
            Control::Status { text: env.t("link.publicBaseBad").to_owned(), tone: Tone::Danger },
        ));
    }

    let copy_options = vec![
        Opt::new(CopyFormat::Url.as_str(), env.t("link.copyUrl")),
        Opt::new(CopyFormat::Markdown.as_str(), env.t("link.copyMarkdown")),
    ];
    rows.push(Field::new(
        "copyAs",
        env.t("link.copyAs"),
        Control::Choice { options: copy_options, value: config.copy_as.as_str().to_owned() },
    ));

    Section { title: env.t("link.title").to_owned(), hint: String::new(), rows }
}

fn test_section(host: &ImageHost, missing: &[Missing], env: &Env) -> Section {
    let label = env.t(if host.ui.busy { "test.running" } else { "test.run" }).to_owned();
    let mut test_button = Field::new("test", env.t("test.runTitle"), Control::Button { label });
    if host.ui.busy {
        test_button.disabled = env.t("test.disabledBusy").to_owned();
    } else if !missing.is_empty() {
        test_button.disabled = env.t("test.disabledSetup").to_owned();
    }

    let mut upload_file = field_with_help(
        "uploadFile",
        env.t("test.uploadFile"),
        env.t("test.uploadFileHelp").to_owned(),
        Control::Path { value: String::new(), folder: false },
    );
    if host.ui.busy {
        upload_file.disabled = env.t("test.disabledBusy").to_owned();
    }

    Section {
        title: env.t("test.title").to_owned(),
        hint: env.t("test.hint").to_owned(),
        rows: vec![test_button, upload_file],
    }
}

pub fn settings(host: &ImageHost, env: &Env) -> Node {
    let missing = missing_of(&host.config, host.ui.keys);
    let sections = [
        status_section(host, &missing, env),
        storage_section(host, env),
        keys_section(host, env),
        link_section(host, env),
        test_section(host, &missing, env),
    ];
    form(sections).on(Act::Form).into()
}
