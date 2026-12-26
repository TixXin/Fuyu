use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::task::{Context, Poll};

use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_system_base::timer::Wait;
use serde_json::Value;

use crate::clock::{date_text, iso_text};
use crate::json::Json;
use crate::steps::{self, Host, Made};
use crate::template::Values;
use crate::transform::{MOST_OUTPUT, StepError, too_large};
use crate::map::Map;
use crate::services::Timer;

pub const MOST_RUN_MS: u64 = 60_000;
const MOST_EXECUTED: usize = 100;
const CANCELED: u8 = 1;
const TURNED_OFF: u8 = 2;

#[derive(Debug, Default)]
pub struct Control(AtomicU8);

impl Control {
    pub fn cancel(&self) {
        self.0.store(CANCELED, Ordering::SeqCst);
    }

    pub fn turn_off(&self) {
        let _ = self.0.compare_exchange(0, TURNED_OFF, Ordering::SeqCst, Ordering::SeqCst);
    }

    pub fn canceled(&self) -> bool {
        self.0.load(Ordering::SeqCst) == CANCELED
    }

    fn turned_off(&self) -> bool {
        self.0.load(Ordering::SeqCst) == TURNED_OFF
    }
}

pub struct Job {
    pub doc: Value,
    pub input: Json,
    pub input_kind: String,
    pub params: Map<String, Json>,
    pub secret_prefix: String,
    pub mac: bool,
    pub zh: bool,
    pub now_ms: i64,
    pub offset_min: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    pub step: usize,
    pub kind: String,
    pub error: StepError,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub shown: Vec<Shown>,
    pub ai_local: Option<bool>,
    pub stopped: Option<Stopped>,
    pub canceled: bool,
}

struct Limit<'a> {
    over: Option<BoxFuture<'a, Result<(), fuyu_plugin::Failure>>>,
}

impl<'a> Limit<'a> {
    fn new(timer: &'a dyn Timer, millis: u64) -> Self {
        Self { over: Some(timer.wait(Caller::default(), Wait::new(millis))) }
    }

    fn up(&mut self, context: &mut Context) -> bool {
        let Some(over) = self.over.as_mut() else { return false };
        match Pin::new(over).poll(context) {
            Poll::Ready(found) => {
                self.over = None;
                found.is_ok()
            }
            Poll::Pending => false,
        }
    }
}

async fn guard<T>(work: impl Future<Output = Result<T, StepError>>, timer: &dyn Timer, millis: u64, whole: &mut Limit<'_>, control: &Control) -> Result<T, StepError> {
    let mut work = pin!(work);
    let mut step: Option<Limit> = None;
    poll_fn(|context| {
        if control.canceled() {
            return Poll::Ready(Err(StepError::new("canceled", "")));
        }
        if let Poll::Ready(found) = work.as_mut().poll(context) {
            return Poll::Ready(found);
        }
        let late = step.get_or_insert_with(|| Limit::new(timer, millis)).up(context);
        if late || whole.up(context) {
            return Poll::Ready(Err(StepError::new("timeout", "the step took too long")));
        }
        Poll::Pending
    })
    .await
}

struct Run<'a> {
    host: &'a Host,
    job: &'a Job,
    control: &'a Control,
    progress: &'a (dyn Fn(usize) + Send + Sync),
    values: Values,
    outcome: Outcome,
    whole: Limit<'a>,
    executed: usize,
    top: usize,
    failed: Option<String>,
}

impl Run<'_> {
    fn list<'b>(&'b mut self, steps: &'b [Value], depth: usize) -> BoxFuture<'b, Result<(), StepError>> {
        Box::pin(async move {
            for (at, step) in steps.iter().enumerate() {
                if depth == 0 {
                    self.top = at + 1;
                    (self.progress)(self.top);
                }
                let kind = step.get("type").and_then(Value::as_str).unwrap_or_default();
                if let Err(error) = self.one(step, kind, depth).await {
                    self.failed.get_or_insert_with(|| kind.to_owned());
                    return Err(error);
                }
            }
            Ok(())
        })
    }

    async fn one(&mut self, step: &Value, kind: &str, depth: usize) -> Result<(), StepError> {
        if self.control.canceled() {
            return Err(StepError::new("canceled", ""));
        }
        if self.control.turned_off() {
            return Err(StepError::new("turned-off", ""));
        }
        self.executed += 1;
        if self.executed > MOST_EXECUTED {
            return Err(StepError::new("bad-input", "more than 100 steps were run"));
        }
        let id = step.get("id").and_then(Value::as_str);
        if kind == "branch" {
            let side = if steps::holds(step.get("when"), &self.values, &self.job.input_kind)? { "then" } else { "else" };
            let inner = step.get(side).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            self.list(inner, depth + 1).await?;
            if let (Some(id), Some(prev)) = (id, self.values.prev.clone()) {
                self.values.steps.insert(id.into(), prev);
            }
            return Ok(());
        }
        let millis = steps::patience(step, kind);
        let work = steps::perform(self.host, self.job, step, kind, &self.values);
        let Made { output, shown, ai_local } = guard(work, &*self.host.timer, millis, &mut self.whole, self.control).await?;
        self.outcome.shown.extend(shown);
        self.outcome.ai_local = ai_local.or(self.outcome.ai_local);
        if let Some(output) = output {
            if matches!(&output, Json::Str(text) if text.len() > MOST_OUTPUT) {
                return Err(too_large());
            }
            if let Some(id) = id {
                self.values.steps.insert(id.into(), output.clone());
            }
            self.values.prev = Some(output);
        }
        Ok(())
    }
}

pub async fn run(host: Arc<Host>, job: Job, control: Arc<Control>, progress: impl Fn(usize) + Send + Sync) -> Outcome {
    let values = Values {
        input: job.input.clone(),
        now: iso_text(job.now_ms),
        today: date_text(job.now_ms, job.offset_min),
        params: job.params.clone(),
        ..Values::default()
    };
    let mut run = Run {
        host: &host,
        job: &job,
        control: &control,
        progress: &progress,
        values,
        outcome: Outcome::default(),
        whole: Limit::new(&*host.timer, MOST_RUN_MS),
        executed: 0,
        top: 0,
        failed: None,
    };
    let steps = job.doc.get("steps").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    if let Err(error) = run.list(steps, 0).await {
        if error.code == "canceled" {
            run.outcome.canceled = true;
        } else {
            run.outcome.stopped = Some(Stopped { step: run.top, kind: run.failed.take().unwrap_or_default(), error });
        }
    }
    run.outcome
}
