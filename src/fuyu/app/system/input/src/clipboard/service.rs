use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_input::clipboard::{
    Borrow, Borrowed, Clipboard as Contract, Current, Formats, GiveBack, Owner, Read, Write,
};

use super::Clipboard;

pub struct ClipboardService(pub Clipboard);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Contract for ClipboardService {
    fn read(&self, caller: Caller, request: Read) -> Answer<'_, Current> {
        let (clipboard, who) = (self.0.clone(), owner(&caller).to_owned());
        in_background(move || clipboard.read(&who, &request))
    }

    fn write(&self, caller: Caller, request: Write) -> Answer<'_, ()> {
        let (clipboard, who) = (self.0.clone(), owner(&caller).to_owned());
        in_background(move || clipboard.write(&who, request))
    }

    fn formats(&self, _caller: Caller, _: ()) -> Answer<'_, Formats> {
        let clipboard = self.0.clone();
        in_background(move || clipboard.formats())
    }

    fn owner(&self, _caller: Caller, _: ()) -> Answer<'_, Owner> {
        let clipboard = self.0.clone();
        in_background(move || clipboard.owner())
    }

    fn borrow(&self, caller: Caller, request: Borrow) -> Answer<'_, Borrowed> {
        let (clipboard, who) = (self.0.clone(), owner(&caller).to_owned());
        in_background(move || clipboard.lend(&who, request))
    }

    fn give_back(&self, caller: Caller, request: GiveBack) -> Answer<'_, ()> {
        let (clipboard, who) = (self.0.clone(), owner(&caller).to_owned());
        in_background(move || clipboard.give_back(&who, request.loan))
    }
}
