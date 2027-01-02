use std::{path::PathBuf, sync::Arc};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error as _, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use wasmi::{
    Config, Engine, Error, ExternType, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TrapCode, TypedFunc, Val, ValType,
};

use super::{
    fence::Fence,
    seat::Seat,
    tape::Tape,
    wasi::{self, NOSYS, Wasi},
};
use crate::frame::LIMIT;

pub const FUEL_EACH: u64 = 1_000_000_000;
const CODE_LIMIT: u64 = 64 << 20;
const TABLES: usize = 8;
const TABLE_ELEMENTS: usize = 100_000;
const TURN_LIMIT: usize = 16 << 20;
const TURN_MESSAGES: usize = 65_536;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Load {
    pub code: PathBuf,
    pub data: PathBuf,
    pub memory_mb: u32,
    #[serde(default)]
    pub tape: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    Code,
    Endless,
    Memory,
    Oversize,
    Load,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    pub why: Why,
    pub detail: String,
}

#[derive(Debug)]
pub struct Fell {
    pub pieces: Vec<Vec<u8>>,
    pub gone: Gone,
}

impl From<Gone> for Fell {
    fn from(gone: Gone) -> Self {
        Self {
            pieces: Vec::new(),
            gone,
        }
    }
}

impl Gone {
    pub fn new(why: Why, detail: impl Into<String>) -> Self {
        Self {
            why,
            detail: detail.into(),
        }
    }

    fn while_running(error: &Error) -> Self {
        let why = match error.as_trap_code() {
            Some(TrapCode::OutOfFuel) => Why::Endless,
            Some(TrapCode::GrowthOperationLimited | TrapCode::OutOfSystemMemory) => Why::Memory,
            _ => Why::Code,
        };
        Self::new(why, error.to_string())
    }

    fn while_loading(error: &impl ToString) -> Self {
        Self::new(Why::Load, error.to_string())
    }
}

pub struct State {
    limits: StoreLimits,
    pub wasi: Wasi,
}

pub struct Machine {
    store: Store<State>,
    init: Option<(Linker<State>, Module)>,
    calls: Option<Calls>,
}

#[derive(Clone)]
struct Calls {
    buffer: TypedFunc<u32, u32>,
    turn: TypedFunc<u32, u64>,
    memory: Memory,
}

fn engine() -> Engine {
    let mut config = Config::default();
    config.consume_fuel(true);
    Engine::new(&config)
}

fn link(engine: &Engine, module: &Module) -> Result<Linker<State>, Gone> {
    let mut linker = Linker::<State>::new(engine);
    wasi::link(&mut linker).map_err(|error| Gone::while_loading(&error))?;
    for import in module.imports() {
        let ExternType::Func(ty) = import.ty() else {
            continue;
        };
        let soft = matches!(ty.results(), [ValType::I32]);
        let name = format!("{}.{}", import.module(), import.name());
        let taken = linker.func_new(
            import.module(),
            import.name(),
            ty.clone(),
            move |_caller, _params, results| {
                if soft {
                    results[0] = Val::I32(NOSYS as i32);
                    return Ok(());
                }
                Err(Error::new(format!("{name} is not available")))
            },
        );
        drop(taken);
    }
    Ok(linker)
}

#[derive(Default)]
struct Pieces {
    done: Vec<Vec<u8>>,
    messages: usize,
    oversize: Option<String>,
}

impl Pieces {
    fn add(&mut self, text: &[u8]) -> Result<(), String> {
        self.messages += 1;
        if self.messages > TURN_MESSAGES {
            return Err(format!(
                "it gave more than {TURN_MESSAGES} messages in one turn"
            ));
        }
        if text.len() + 2 > LIMIT {
            return Err(format!(
                "one message has {} bytes, the limit is {LIMIT}",
                text.len()
            ));
        }
        match self.done.last_mut() {
            Some(piece) if piece.len() + text.len() + 2 <= LIMIT => piece.push(b','),
            _ => self.done.push(vec![b'[']),
        }
        if let Some(piece) = self.done.last_mut() {
            piece.extend_from_slice(text);
        }
        Ok(())
    }
}

impl<'de> Visitor<'de> for &mut Pieces {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a list of messages")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut messages: A) -> Result<(), A::Error> {
        while let Some(message) = messages.next_element::<&RawValue>()? {
            if let Err(why) = self.add(message.get().as_bytes()) {
                self.oversize = Some(why);
                return Err(A::Error::custom("too large"));
            }
        }
        Ok(())
    }
}

fn append(pieces: &mut Pieces, answer: &[u8]) -> Result<(), Gone> {
    let before = (
        pieces.done.len(),
        pieces.done.last().map_or(0, Vec::len),
        pieces.messages,
    );
    let mut input = serde_json::Deserializer::from_slice(answer);
    let read = input
        .deserialize_seq(&mut *pieces)
        .and_then(|()| input.end());
    let outcome = match pieces.oversize.take() {
        Some(why) => Err(Gone::new(Why::Oversize, why)),
        None => read.map_err(|error| Gone::new(Why::Code, format!("bad messages: {error}"))),
    };
    if outcome.is_err() {
        pieces.done.truncate(before.0);
        if let Some(last) = pieces.done.last_mut() {
            last.truncate(before.1);
        }
        pieces.messages = before.2;
    }
    outcome
}

fn finish(mut pieces: Pieces) -> Vec<Vec<u8>> {
    if pieces.done.is_empty() {
        pieces.done.push(vec![b'[']);
    }
    for piece in &mut pieces.done {
        piece.push(b']');
    }
    pieces.done
}

fn cut(answer: Vec<u8>) -> Result<Vec<Vec<u8>>, Gone> {
    if answer.len() <= 2 * TURN_MESSAGES {
        return Ok(vec![answer]);
    }
    let mut pieces = Pieces::default();
    match append(&mut pieces, &answer) {
        Err(gone) if gone.why == Why::Code && answer.len() <= LIMIT => Ok(vec![answer]),
        Err(gone) => Err(gone),
        Ok(()) => Ok(finish(pieces)),
    }
}

impl Machine {
    pub fn new(load: &Load, seat: &Seat, tape: Tape) -> Result<Self, Gone> {
        let engine = engine();
        let size = std::fs::metadata(&load.code).map_or(0, |meta| meta.len());
        if size > CODE_LIMIT {
            let detail = format!("its code has {size} bytes, the limit is {CODE_LIMIT}");
            return Err(Gone::new(Why::Load, detail));
        }
        let code = std::fs::read(&load.code)
            .map_err(|error| Gone::new(Why::Load, format!("{}: {error}", load.code.display())))?;
        if !tape.plays() {
            std::fs::create_dir_all(&load.data).map_err(|error| Gone::while_loading(&error))?;
        }
        let module = Module::new(&engine, &code).map_err(|error| Gone::while_loading(&error))?;
        drop(code);
        let linker = link(&engine, &module)?;
        let limits = StoreLimitsBuilder::new()
            .memory_size((load.memory_mb as usize) << 20)
            .memories(1)
            .tables(TABLES)
            .table_elements(TABLE_ELEMENTS)
            .instances(1)
            .trap_on_grow_failure(true)
            .build();
        let wasi = Wasi::new(
            Fence::new(&load.data),
            Arc::clone(&seat.waiting),
            Arc::clone(&seat.stop),
            tape,
            seat.teller(),
        );
        let mut store = Store::new(&engine, State { limits, wasi });
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(FUEL_EACH)
            .map_err(|error| Gone::while_loading(&error))?;
        Ok(Self {
            store,
            init: Some((linker, module)),
            calls: None,
        })
    }

    pub fn begin(&mut self) -> Result<(), Gone> {
        let (linker, module) = self
            .init
            .take()
            .ok_or_else(|| Gone::new(Why::Load, "the plugin was already begun"))?;
        let store = &mut self.store;
        let instance = linker
            .instantiate_and_start(&mut *store, &module)
            .map_err(|error| Gone::while_loading(&error))?;
        if let Ok(begin) = instance.get_typed_func::<(), ()>(&*store, "_initialize")
            && let Err(error) = begin.call(&mut *store, ())
        {
            return Err(self.fell(&error, 0));
        }
        let store = &mut self.store;
        self.calls = Some(Calls {
            buffer: instance
                .get_typed_func(&*store, "fuyu_buffer")
                .map_err(|error| Gone::while_loading(&error))?,
            turn: instance
                .get_typed_func(&*store, "fuyu_turn")
                .map_err(|error| Gone::while_loading(&error))?,
            memory: instance
                .get_memory(&*store, "memory")
                .ok_or_else(|| Gone::new(Why::Load, "the plugin exports no memory"))?,
        });
        Ok(())
    }

    pub fn turn(&mut self, messages: u32, input: &[u8]) -> Result<Vec<Vec<u8>>, Fell> {
        self.tape().turn(messages, input);
        self.store.data_mut().wasi.new_turn();
        let batch: Vec<&RawValue> = serde_json::from_slice(input)
            .map_err(|error| Gone::new(Why::Code, format!("bad batch: {error}")))?;
        if batch.len() <= 1 {
            return self.run(input, 1).and_then(cut).map_err(Fell::from);
        }
        let mut pieces = Pieces::default();
        let mut size = 0;
        let partial = |pieces: Pieces, gone: Gone| Fell {
            pieces: if pieces.done.is_empty() {
                Vec::new()
            } else {
                finish(pieces)
            },
            gone,
        };
        for (index, message) in batch.iter().enumerate() {
            if self.store.data().wasi.stop.leaving() {
                return Err(partial(pieces, Gone::new(Why::Code, "stopped")));
            }
            let single = format!("[{}]", message.get());
            let answer = match self.run(single.as_bytes(), index + 1) {
                Ok(answer) => answer,
                Err(gone) => return Err(partial(pieces, gone)),
            };
            size += answer.len();
            if size > TURN_LIMIT {
                let gone = Gone::new(Why::Oversize, "the combined answer is too large");
                return Err(partial(pieces, gone));
            }
            if let Err(gone) = append(&mut pieces, &answer) {
                return Err(partial(pieces, gone));
            }
        }
        Ok(finish(pieces))
    }

    pub fn tape(&mut self) -> &mut Tape {
        &mut self.store.data_mut().wasi.tape
    }

    fn run(&mut self, input: &[u8], number: usize) -> Result<Vec<u8>, Gone> {
        let calls = self.calls.clone();
        let calls = calls.ok_or_else(|| Gone::new(Why::Load, "the plugin was not begun"))?;
        let length = u32::try_from(input.len())
            .map_err(|_| Gone::new(Why::Oversize, "the batch is too large"))?;
        self.store
            .set_fuel(FUEL_EACH)
            .map_err(|error| Gone::while_loading(&error))?;
        let at = calls.buffer.call(&mut self.store, length);
        let at = at.map_err(|error| self.fell(&error, number))?;
        calls
            .memory
            .write(&mut self.store, at as usize, input)
            .map_err(|_| Gone::new(Why::Code, "the plugin gave a buffer outside its memory"))?;
        let packed = calls.turn.call(&mut self.store, length);
        let packed = packed.map_err(|error| self.fell(&error, number))?;
        let (at, length) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
        if length > TURN_LIMIT {
            let detail = format!("it gave {length} bytes in one turn, the limit is {TURN_LIMIT}");
            return Err(Gone::new(Why::Oversize, detail));
        }
        calls
            .memory
            .data(&self.store)
            .get(at..at.saturating_add(length))
            .map(<[u8]>::to_vec)
            .ok_or_else(|| Gone::new(Why::Code, "the plugin answered from outside its memory"))
    }

    fn fell(&mut self, error: &Error, number: usize) -> Gone {
        match self.store.data_mut().wasi.overslept() {
            Some(ms) => Gone::new(
                Why::Endless,
                format!("it asked to sleep for {ms} ms in one turn"),
            ),
            None if number > 0 && matches!(error.as_trap_code(), Some(TrapCode::OutOfFuel)) => {
                Gone::new(Why::Endless, format!("message {number}: {error}"))
            }
            None => Gone::while_running(error),
        }
    }

    pub fn take_lines(&mut self) -> Vec<String> {
        self.store.data_mut().wasi.take_lines()
    }

    pub fn finish_lines(&mut self) -> Vec<String> {
        self.store.data_mut().wasi.finish_lines()
    }
}
