use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_clipboard::{
    CopyEntry, Count, Detail, EditText, Entry, History, Id, Ids, Kind, List, Listing, PAGE, Pause, SetFavorite, SetNote,
    Status,
};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_data::db::Db;
use fuyu_system_base::Content as Piece;
use fuyu_system_data::fs::{At, Fs, Put, Remove, Stat, State};
use fuyu_system_input::clipboard::{Clipboard, Content, Data, Write};

use crate::book::{Book, Shared, lock};
use crate::command::{flatten_command, looks_like_split_command};
use crate::find::{Query, select};
use crate::item::Item;
use crate::missing::is_remote_path;
use crate::reading::words;
use crate::{Act, intake, store};

pub const HANDED: &str = "handed";
const MOST_INLINE: usize = 512 << 10;

#[derive(Clone)]
pub struct Services {
    pub clipboard: Arc<dyn Clipboard>,
    pub db: Arc<dyn Db>,
    pub fs: Arc<dyn Fs>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn missing() -> Failure {
    Failure::new(Failure::NOT_FOUND, "no such entry")
}

pub async fn whole(book: &Shared, db: &dyn Db, id: &str) -> Result<(Item, Option<String>, Option<String>), Failure> {
    let (item, handle, waiting) = {
        let book = lock(book);
        let item = book.find(id).cloned().ok_or_else(missing)?;
        (item, book.db, book.writes.side.get(id).cloned())
    };
    let mut text = item.text.clone();
    let mut html = item.html.clone();
    if item.long {
        let side = match (waiting, handle) {
            (Some(side), _) => side,
            (None, Some(handle)) => store::side(db, handle, id).await?.ok_or_else(missing)?,
            (None, None) => return Err(Failure::new(Failure::NOT_READY, "the history file is not open")),
        };
        text = side.0.or(text);
        html = side.1;
    }
    Ok((item, text, html))
}

pub(crate) fn full_path(data_dir: &str, path: &str) -> String {
    let absolute = path.starts_with('/') || path.contains(':') || path.starts_with('\\');
    if absolute || data_dir.is_empty() {
        return path.to_owned();
    }
    format!("{}/{path}", data_dir.replace('\\', "/").trim_end_matches('/'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Original,
    Plain,
    Path,
    Words,
}

fn quoted(path: &str) -> String {
    format!("\"{path}\"")
}

async fn all_gone(fs: &dyn Fs, paths: &[String]) -> bool {
    if paths.is_empty() || paths.iter().any(|path| is_remote_path(path)) {
        return false;
    }
    let request = Stat { paths: paths.to_vec() };
    let states = fs.stat(Caller::default(), request).await.unwrap_or_default();
    !states.is_empty() && states.iter().all(|status| status.state == State::Missing)
}

async fn put_long(fs: &dyn Fs, path: &str, text: &str) -> Result<(), Failure> {
    for (n, piece) in store::pieces(text).enumerate() {
        let put = Put { path: path.to_owned(), content: Piece::Text(piece.to_owned()) };
        match n {
            0 => fs.write(Caller::default(), put).await?,
            _ => fs.append(Caller::default(), put).await?,
        }
    }
    Ok(())
}

async fn hand_over(book: &Shared, services: &Services, mut content: Content, unrecorded: bool, private: bool) -> Result<(), Failure> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let inline = |data: &Option<Data>| if let Some(Data::Inline(text)) = data { text.len() } else { 0 };
    let is_long = inline(&content.text) + inline(&content.html) > MOST_INLINE;
    if is_long && private {
        return Err(Failure::new(Failure::TOO_LARGE, "a long private text is not written to a file"));
    }
    if !is_long {
        return services.clipboard.write(Caller::default(), Write { content, unrecorded }).await;
    }
    let data_dir = lock(book).data_dir.clone();
    let fs = &*services.fs;
    fs.create_dir(Caller::default(), At { path: HANDED.to_owned() }).await?;
    let mut files = Vec::new();
    let mut done = Ok(());
    for (data, ending) in [(&mut content.text, "txt"), (&mut content.html, "html")] {
        if let Some(Data::Inline(text)) = data
            && done.is_ok()
        {
            let path = format!("{HANDED}/{}.{ending}", NEXT.fetch_add(1, Ordering::Relaxed));
            done = put_long(fs, &path, text).await;
            *data = Some(Data::Path(full_path(&data_dir, &path)));
            files.push(path);
        }
    }
    if done.is_ok() {
        done = services.clipboard.write(Caller::default(), Write { content, unrecorded }).await;
    }
    for path in files {
        let request = Remove { path, recursive: false, permanent: true };
        if let Err(failure) = fs.remove(Caller::default(), request).await {
            eprintln!("a long text was not cleared away: {}", failure.code);
        }
    }
    done
}

pub async fn copy_out(
    book: Shared,
    services: Services,
    id: String,
    form: Form,
    join: bool,
    at: i64,
) -> Result<(), Failure> {
    let (item, text, html) = whole(&book, &*services.db, &id).await?;
    let mut unrecorded = item.masked || item.private;
    let content = match item.kind {
        _ if form == Form::Words => Content::text(words(&item).ok_or_else(missing)?),
        Kind::Text => match text.as_deref().filter(|text| join && looks_like_split_command(text)) {
            Some(split) => {
                unrecorded = true;
                Content::text(flatten_command(split))
            }
            None => Content {
                text: text.map(Data::Inline),
                html: html.filter(|_| form == Form::Original).map(Data::Inline),
                ..Content::default()
            },
        },
        Kind::Image => {
            let image = item.image.as_ref().filter(|_| !item.lost).ok_or_else(missing)?;
            let path = full_path(&lock(&book).data_dir, &image.original_path);
            if form == Form::Original {
                Content { image: Some(Data::Path(path)), ..Content::default() }
            } else {
                unrecorded = true;
                Content::text(quoted(&path))
            }
        }
        Kind::Files => {
            let files = item.files.clone().unwrap_or_default();
            if form == Form::Original {
                if all_gone(&*services.fs, &files).await {
                    return Err(missing());
                }
                Content { files, ..Content::default() }
            } else {
                unrecorded = true;
                Content::text(files.iter().map(|path| quoted(path)).collect::<Vec<_>>().join(" "))
            }
        }
    };
    hand_over(&book, &services, content, unrecorded, item.private).await?;
    lock(&book).note_copied(&id, at);
    Ok(())
}

pub struct Server {
    pub book: Shared,
    pub services: Services,
    pub handle: Handle<Act>,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Server {
    fn read<T>(&self, look: impl FnOnce(&Book) -> T) -> Result<T, Failure> {
        let book = lock(&self.book);
        if !book.loaded {
            return Err(Failure::new(Failure::NOT_READY, "the history is still being read"));
        }
        Ok(look(&book))
    }

    async fn change<T>(&self, make: impl FnOnce(&mut Book) -> Result<T, Failure>) -> Result<T, Failure> {
        self.read(|_| ())?;
        let made = make(&mut lock(&self.book))?;
        self.handle.post(Act::Touched);
        let Services { db, fs, .. } = self.services.clone();
        store::flush(Arc::clone(&self.book), db, fs).await?;
        Ok(made)
    }
}

fn entry(book: &Book, id: &str) -> Result<Entry, Failure> {
    book.find(id).map(Item::entry).ok_or_else(missing)
}

impl History for Server {
    fn list(&self, _caller: Caller, request: List) -> Answer<'_, Listing> {
        Box::pin(async move {
            self.read(|book| {
                let query = Query::read(&request.query);
                let found = select(&book.items, request.only, &query, now(), book.offset_ms);
                let limit = if request.limit == 0 { PAGE } else { request.limit.min(PAGE) };
                Listing {
                    total: u32::try_from(found.len()).unwrap_or(u32::MAX),
                    entries: found
                        .into_iter()
                        .skip(request.offset as usize)
                        .take(limit as usize)
                        .map(Item::entry)
                        .collect(),
                }
            })
        })
    }

    fn get(&self, _caller: Caller, request: Id) -> Answer<'_, Detail> {
        Box::pin(async move {
            self.read(|_| ())?;
            let (item, text, html) = whole(&self.book, &*self.services.db, &request.id).await?;
            let shown = !item.masked && item.kind == Kind::Text;
            Ok(Detail { entry: item.entry(), text: text.filter(|_| shown), html: html.filter(|_| shown) })
        })
    }

    fn get_part(&self, caller: Caller, request: fuyu_contracts_clipboard::ReadPart) -> Answer<'_, fuyu_contracts_clipboard::TextPart> {
        Box::pin(async move {
            let detail = self.get(caller, Id { id: request.id }).await?;
            detail.part(request.html, request.offset)
        })
    }

    fn copy(&self, _caller: Caller, request: CopyEntry) -> Answer<'_, ()> {
        Box::pin(async move {
            self.read(|_| ())?;
            let form = if request.plain { Form::Plain } else { Form::Original };
            copy_out(Arc::clone(&self.book), self.services.clone(), request.id, form, false, now()).await?;
            if let Err(failure) = self.change(|_| Ok(())).await {
                eprintln!("the history could not be written: {}", failure.code);
            }
            Ok(())
        })
    }

    fn set_favorite(&self, _caller: Caller, request: SetFavorite) -> Answer<'_, Count> {
        Box::pin(self.change(move |book| Ok(Count { count: book.set_favorite(&request.ids, request.favorite) })))
    }

    fn remove(&self, _caller: Caller, request: Ids) -> Answer<'_, Count> {
        Box::pin(self.change(move |book| Ok(Count { count: book.remove(&request.ids, now()) })))
    }

    fn restore(&self, _caller: Caller, _: ()) -> Answer<'_, Count> {
        Box::pin(self.change(|book| Ok(Count { count: book.restore(now()) })))
    }

    fn set_note(&self, _caller: Caller, request: SetNote) -> Answer<'_, Entry> {
        Box::pin(self.change(move |book| {
            book.set_note(&request.id, &request.note);
            entry(book, &request.id)
        }))
    }

    fn edit(&self, _caller: Caller, request: EditText) -> Answer<'_, Entry> {
        Box::pin(self.change(move |book| {
            if request.text.trim().is_empty() {
                return Err(Failure::new(Failure::BAD_PARAMS, "there is nothing to save"));
            }
            let hash = intake::text_hash(&request.text);
            if !book.edit(&request.id, &request.text, hash, now()) {
                return Err(missing());
            }
            entry(book, &request.id)
        }))
    }

    fn clear(&self, _caller: Caller, _: ()) -> Answer<'_, Count> {
        Box::pin(self.change(|book| Ok(Count { count: book.clear() })))
    }

    fn pause(&self, _caller: Caller, request: Pause) -> Answer<'_, Status> {
        Box::pin(self.change(move |book| {
            book.pause(request.minutes, now());
            Ok(book.status(now()))
        }))
    }

    fn resume(&self, _caller: Caller, _: ()) -> Answer<'_, Status> {
        Box::pin(self.change(|book| {
            book.resume();
            Ok(book.status(now()))
        }))
    }

    fn status(&self, _caller: Caller, _: ()) -> Answer<'_, Status> {
        Box::pin(async move { self.read(|book| book.status(now())) })
    }
}
