use std::{path::PathBuf, sync::Arc};

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::in_background,
};
use fuyu_system_input::drag::{DragFiles, DragOutcome, Dragging as Contract};

pub type Carry = Arc<dyn Fn(Vec<PathBuf>) -> BoxFuture<'static, Option<DragOutcome>> + Send + Sync>;

pub struct DragService {
    pub carry: Carry,
}

impl Contract for DragService {
    fn start(&self, _: Caller, request: DragFiles) -> BoxFuture<'_, Result<DragOutcome, Failure>> {
        let carry = Arc::clone(&self.carry);
        Box::pin(async move {
            let files = in_background(move || super::there(request.files)).await?;
            carry(files)
                .await
                .ok_or_else(|| Failure::from(Error::unsupported("the main program cannot drag files right now")))
        })
    }
}
