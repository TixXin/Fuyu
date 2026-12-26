#![allow(dead_code)]

use std::sync::Arc;

use file_search::FileSearch;
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{IconSource, Node};
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_data::scan::{FakeScan, ScanV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_machine::process::{FakeProcess, Output, ProcessV1};

const CARGO: &str = include_str!("../../Cargo.toml");

pub const HOME: &str = "C:/Users/t";
pub const DOWNLOADS: &str = "C:/Users/t/Downloads";
pub const ES: &str = "C:/Program Files/Everything/es.exe";

pub struct World {
    pub fs: Arc<FakeFs>,
    pub scan: Arc<FakeScan>,
    pub process: Arc<FakeProcess>,
    pub shell: Arc<FakeShellIntegration>,
    pub timer: Arc<FakeTimer>,
    pub island: Arc<FakeIsland>,
}

fn known(home: &str) -> KnownDirs {
    let under = |name: &str| Some(format!("{home}/{name}"));
    KnownDirs {
        home: Some(home.to_owned()),
        desktop: under("Desktop"),
        downloads: under("Downloads"),
        documents: under("Documents"),
        local_data: under("AppData/Local"),
        ..KnownDirs::default()
    }
}

impl World {
    pub fn bare() -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.set_known(known(HOME));
        Self {
            fs,
            scan: Arc::default(),
            process: Arc::default(),
            shell: Arc::default(),
            timer: Arc::default(),
            island: Arc::default(),
        }
    }

    pub fn windows() -> Self {
        let world = Self::bare();
        world.file("C:/Program Files/Everything/Everything.exe");
        world.file(ES);
        world
    }

    pub fn mac() -> Self {
        let world = Self::bare();
        world.fs.set_known(known("/Users/t"));
        world
    }

    pub fn file(&self, path: &str) {
        self.fs.put(path, Vec::new());
    }

    pub fn es(&self, lines: &[&str]) {
        self.process.set_output(ES, printed(lines));
    }

    fn base(&self) -> Fake<FileSearch> {
        Fake::new()
            .manifest(CARGO)
            .system("windows")
            .serve::<FsV1>(self.fs.clone())
            .serve::<ScanV1>(self.scan.clone())
            .serve::<TimerV1>(self.timer.clone())
    }

    pub fn fake(&self) -> Fake<FileSearch> {
        self.base().serve::<ProcessV1>(self.process.clone()).serve::<ShellIntegrationV1>(self.shell.clone())
    }

    pub fn without_process(&self) -> Fake<FileSearch> {
        self.base().serve::<ShellIntegrationV1>(self.shell.clone())
    }

    pub fn without_shell(&self) -> Fake<FileSearch> {
        self.base().serve::<ProcessV1>(self.process.clone())
    }

    pub fn open(&self) -> Fake<FileSearch> {
        let mut fake = self.fake().serve::<IslandV1>(self.island.clone()).start();
        fake.show(&page());
        fake
    }
}

pub fn printed(lines: &[&str]) -> Output {
    let stdout = lines.iter().map(|line| format!("{line}\r\n")).collect();
    Output { code: Some(0), stdout, ..Output::default() }
}

pub fn page() -> Surface {
    Surface::new(Point::IslandPage, "main")
}

pub fn settings() -> Surface {
    Surface::new(Point::Settings, "tools")
}

fn children(fake: &mut Fake<FileSearch>) -> Vec<Node> {
    match fake.render(&page()) {
        Node::Stack(stack) => stack.children,
        other => vec![other],
    }
}

pub fn rows(fake: &mut Fake<FileSearch>) -> Vec<String> {
    let lists = children(fake).into_iter().filter_map(|node| match node {
        Node::List(list) => Some(list.rows),
        _ => None,
    });
    lists.flatten().map(|row| row.id).collect()
}

pub fn pictures(fake: &mut Fake<FileSearch>) -> Vec<String> {
    let lists = children(fake).into_iter().filter_map(|node| match node {
        Node::List(list) => Some(list.rows),
        _ => None,
    });
    lists
        .flatten()
        .filter_map(|row| match row.lead.as_deref() {
            Some(Node::Icon(icon)) => Some(match &icon.source {
                IconSource::Name(name) => name.clone(),
                IconSource::FileType(ending) => format!("type:{ending}"),
                _ => "other".to_owned(),
            }),
            _ => None,
        })
        .collect()
}

pub fn typed(fake: &mut Fake<FileSearch>) -> String {
    let field = children(fake).into_iter().find_map(|node| match node {
        Node::Input(input) => Some(input.value),
        _ => None,
    });
    field.expect("an input")
}
