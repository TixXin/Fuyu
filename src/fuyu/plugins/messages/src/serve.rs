use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_messages::{MAX_LETTERS, Message, Messages, Post, Source, Which};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::Act;
use crate::words::cut;

const LONGEST_SOURCE: usize = 63;
const LONGEST_NAME: usize = 64;
const LONGEST_ID: usize = 512;

#[derive(Clone, Default, PartialEq)]
pub struct Told {
    pub sources: Vec<Source>,
    pub messages: Vec<Message>,
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<Told>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Told> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> Told {
        self.lock().clone()
    }

    pub fn set(&self, told: Told) -> bool {
        let mut held = self.lock();
        let changed = *held != told;
        *held = told;
        changed
    }
}

pub struct Service {
    pub handle: Handle<Act>,
    pub shared: Shared,
}

pub fn checked(post: Post) -> Result<Post, Failure> {
    let bad = |why: &str| Err(Failure::new(Failure::BAD_PARAMS, why));
    let is_letter = |letter: char| {
        letter.is_ascii_lowercase() || letter.is_ascii_digit() || "._-".contains(letter)
    };
    if post.source.is_empty()
        || post.source.len() > LONGEST_SOURCE
        || !post.source.chars().all(is_letter)
    {
        return bad(
            "the source is 1 to 63 lower case letters, digits, dots, underscores and dashes",
        );
    }
    if post.id.is_empty() || post.id.len() > LONGEST_ID {
        return bad("the id is 1 to 512 bytes");
    }
    let mut post = post;
    post.name = cut(&post.name, LONGEST_NAME);
    post.title = cut(&post.title, MAX_LETTERS);
    post.body = cut(&post.body, MAX_LETTERS);
    Ok(post)
}

impl Messages for Service {
    fn sources(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Source>, Failure>> {
        let sources = self.shared.get().sources;
        Box::pin(async move { Ok(sources) })
    }

    fn recent(&self, _: Caller, which: Which) -> BoxFuture<'_, Result<Vec<Message>, Failure>> {
        let mut messages = self.shared.get().messages;
        messages.retain(|message| {
            which
                .source
                .as_ref()
                .is_none_or(|source| *source == message.source)
        });
        Box::pin(async move { Ok(messages) })
    }

    fn seen(&self, _: Caller, which: Which) -> BoxFuture<'_, Result<(), Failure>> {
        self.handle.post(Act::See(which.source));
        Box::pin(async { Ok(()) })
    }

    fn clear(&self, _: Caller, which: Which) -> BoxFuture<'_, Result<(), Failure>> {
        self.handle.post(Act::Clear(which.source));
        Box::pin(async { Ok(()) })
    }

    fn post(&self, caller: Caller, post: Post) -> BoxFuture<'_, Result<(), Failure>> {
        let result = match caller.plugin() {
            Some(plugin) => {
                checked(post).map(|post| self.handle.post(Act::Posted(plugin.to_owned(), post)))
            }
            None => Err(Failure::new(Failure::BAD_PARAMS, "only a plugin can post")),
        };
        Box::pin(async move { result })
    }
}
