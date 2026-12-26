use std::{
    cell::Cell,
    fs, io,
    time::{Duration, Instant},
};

use app_market::update::{Outcome, Plan, Runs, Start, failed_version, keep_previous, pending};

use super::{runs::Here, *};

const PROGRAM: &str = "fuyu.cmd";

struct Desk {
    data: PathBuf,
    first_closes_by_itself: bool,
    opened: Cell<u32>,
}

impl Desk {
    fn ends(&self, words: &str, by_itself: bool) {
        let words = words.split_whitespace().map(str::to_owned);
        let crate::start::Start::Main { watched, .. } = crate::start::read(words, Path::new("")) else { panic!("not the main program") };
        if by_itself && let Some(note) = closing_note(&self.data, watched) {
            fs::write(note, VERSION).unwrap();
        }
    }
}

impl Runs for Desk {
    fn gone(&self, _: u32, _: Duration) -> bool {
        true
    }

    fn install(&self, plan: &Plan) -> io::Result<bool> {
        fs::write(plan.install.join(PROGRAM), "@echo %*> \"%~dp0told.part\"\r\n@move /y \"%~dp0told.part\" \"%~dp0told\" > nul\r\n@exit 0\r\n")?;
        Ok(true)
    }

    fn start(&self, program: &Path) -> io::Result<Box<dyn Start>> {
        let started = Here.start(program)?;
        if self.opened.replace(self.opened.get() + 1) == 0 {
            let (told, until) = (program.with_file_name("told"), Instant::now() + Duration::from_secs(30));
            while !told.is_file() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            self.ends("", true);
            self.ends(&fs::read_to_string(told)?, self.first_closes_by_itself);
        }
        Ok(started)
    }
}

fn a_second_one_is_opened_and_ends(first_closes_by_itself: bool) -> (Outcome, bool, Option<String>, u32) {
    let folder = tempfile::tempdir().unwrap();
    let (install, data) = (folder.path().join("Fuyu"), folder.path().join("data"));
    let work = work(&data);
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&work).unwrap();
    fs::write(install.join(PROGRAM), "@exit 0\r\n").unwrap();
    let plan = Plan {
        from: "0.0.1".into(),
        to: VERSION.into(),
        install,
        program: PROGRAM.into(),
        installer: folder.path().join("package"),
        work,
        waits_for: 1,
        made_ms: 0,
        format: DATA_FORMAT,
        give_up: false,
    };
    keep_previous(&plan).unwrap();
    let desk = Desk { data, first_closes_by_itself, opened: Cell::default() };
    let outcome = finish(&plan, &desk);
    let is_old = fs::read_to_string(plan.install.join(PROGRAM)).unwrap() == "@exit 0\r\n";
    assert_eq!(pending(&plan.work).is_some(), !is_old);
    (outcome, is_old, failed_version(&plan.work), desk.opened.get())
}

#[test]
fn a_second_start_that_ends_does_not_hide_that_the_first_one_crashed() {
    let after = a_second_one_is_opened_and_ends(false);
    assert_eq!(after, (Outcome::DidNotStart { restored: true }, true, Some(VERSION.into()), 2));
}

#[test]
fn a_second_start_that_ends_leaves_a_first_one_that_closes_by_itself_alone() {
    let after = a_second_one_is_opened_and_ends(true);
    assert_eq!(after, (Outcome::NotConfirmed, false, None, 1));
}
