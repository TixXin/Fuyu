use std::sync::Arc;

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::in_background,
};
use fuyu_system_input::selection::{Selection, Selections as Contract};

use super::{Desk, Selections};

pub struct SelectionsService<D: Desk>(pub Arc<Selections<D>>);

impl<D: Desk> Contract for SelectionsService<D> {
    fn get(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Selection, Failure>> {
        let selections = Arc::clone(&self.0);
        in_background(move || Ok(selections.get()))
    }
}
