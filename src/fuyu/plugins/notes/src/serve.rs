use std::sync::Arc;

use fuyu_contracts_planner::notes::{Ask, Attach, Daily, Days, Notes, Range, Write};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_base::timer::Timer;
use fuyu_system_data::fs::{At, Fs, Remove};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, Image, Output, Probe, Run};

use crate::book::{IMAGE_FOLDER, MAX_CHARS, Shared, lock};
use crate::day::days_of;
use crate::note::{image_line, with_line};
use crate::Act;

const MAX_PICTURE_BYTES: u64 = 25 * 1024 * 1024;

pub struct Server {
    pub book: Shared,
    pub timer: Arc<dyn Timer>,
    pub image: Arc<dyn Image>,
    pub fs: Arc<dyn Fs>,
    pub handle: Handle<Act>,
}

fn bad(why: &str) -> Failure {
    Failure::new(Failure::BAD_PARAMS, why)
}

fn room(content: &str) -> Result<(), Failure> {
    if content.chars().count() > MAX_CHARS {
        return Err(bad("the note would be longer than 60000 characters"));
    }
    Ok(())
}

impl Server {
    async fn now(&self) -> Result<i64, Failure> {
        let now = self.timer.now(Caller::default(), ()).await?;
        let mut book = lock(&self.book);
        if book.db.is_none() {
            return Err(Failure::new(Failure::NOT_READY, "the notes file is not open"));
        }
        book.clock.offset_minutes = now.utc_offset_minutes;
        if book.roll(now.unix_ms) {
            self.handle.post(Act::Outside);
        }
        Ok(now.unix_ms)
    }

    async fn write(&self, request: Write) -> Result<Daily, Failure> {
        let now = self.now().await?;
        let written = {
            let mut book = lock(&self.book);
            let today = book.today(now);
            match (request.note, request.append) {
                (Some(note), None) => {
                    room(&note)?;
                    book.replace_today(&note, now);
                }
                (None, Some(line)) => {
                    room(&with_line(&book.content_for(&today), &line))?;
                    book.append_today(&line, now);
                }
                _ => return Err(bad("send either note (replace) or append (add a line)")),
            }
            book.day_note(&today, now)
        };
        self.handle.post(Act::Outside);
        Ok(written)
    }

    async fn picture(&self, request: Attach) -> Result<Daily, Failure> {
        let path = request.path;
        if !(path.starts_with('/') || path.starts_with('\\') || path.get(1..2) == Some(":")) {
            return Err(bad("the picture needs a full path"));
        }
        let now = self.now().await?;
        let source = Source::Path(path);
        let info = self.image.info(Caller::default(), Probe { source: source.clone() }).await?;
        if info.size > MAX_PICTURE_BYTES {
            return Err(bad("the picture is larger than 25 MB"));
        }
        self.fs.create_dir(Caller::default(), At { path: IMAGE_FOLDER.to_owned() }).await?;
        let (name, target) = {
            let mut book = lock(&self.book);
            let name = format!("{}.png", book.new_id(now));
            (name.clone(), format!("{}/{name}", book.image_folder()))
        };
        let run = Run {
            source,
            steps: Vec::new(),
            format: Some(Format::Png),
            quality: None,
            output: Output::File(format!("{IMAGE_FOLDER}/{name}")),
        };
        self.image.run(Caller::default(), run).await?;
        let line = image_line(&request.label, &target, "image");
        let written = self.write(Write { note: None, append: Some(line) }).await;
        if written.is_err() {
            self.fs.remove(Caller::default(), Remove { path: target, recursive: false, permanent: false }).await?;
        }
        written
    }
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Notes for Server {
    fn get(&self, _caller: Caller, request: Ask) -> Answer<'_, Daily> {
        Box::pin(async move {
            let now = self.now().await?;
            let book = lock(&self.book);
            let today = book.today(now);
            let date = request.date.unwrap_or_else(|| today.clone());
            if days_of(&date).is_none() {
                return Err(bad("the date is not a day written as YYYY-MM-DD"));
            }
            if date > today {
                return Err(bad("there is no note for a day to come"));
            }
            Ok(book.day_note(&date, now))
        })
    }

    fn set(&self, _caller: Caller, request: Write) -> Answer<'_, Daily> {
        Box::pin(self.write(request))
    }

    fn attach(&self, _caller: Caller, request: Attach) -> Answer<'_, Daily> {
        Box::pin(self.picture(request))
    }

    fn days(&self, _caller: Caller, request: Range) -> Answer<'_, Days> {
        Box::pin(async move {
            let now = self.now().await?;
            if days_of(&request.from).is_none() || days_of(&request.to).is_none() || request.to < request.from {
                return Err(bad("the range is not two days written as YYYY-MM-DD, earlier first"));
            }
            let days = lock(&self.book).days_written(&request.from, &request.to, now);
            Ok(Days { days })
        })
    }
}
