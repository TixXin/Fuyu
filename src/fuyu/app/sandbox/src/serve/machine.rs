use std::{path::PathBuf, sync::Arc};

use serde::{Deserialize, Serialize};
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
    linker: Linker<State>,
    module: Module,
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

fn split(answer: &[u8]) -> Result<Vec<Vec<u8>>, Gone> {
    let messages: Vec<&RawValue> = serde_json::from_slice(answer)
        .map_err(|error| Gone::new(Why::Code, format!("bad messages: {error}")))?;
    let mut pieces: Vec<Vec<u8>> = Vec::new();
    for text in messages.iter().map(|message| message.get().as_bytes()) {
        if text.len() + 2 > LIMIT {
            let detail = format!("one message has {} bytes, the limit is {LIMIT}", text.len());
            return Err(Gone::new(Why::Oversize, detail));
        }
        match pieces.last_mut() {
            Some(piece) if piece.len() + text.len() + 2 <= LIMIT => piece.push(b','),
            _ => pieces.push(vec![b'[']),
        }
        if let Some(piece) = pieces.last_mut() {
            piece.extend_from_slice(text);
        }
    }
    for piece in &mut pieces {
        piece.push(b']');
    }
    Ok(pieces)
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
            linker,
            module,
            calls: None,
        })
    }

    pub fn begin(&mut self) -> Result<(), Gone> {
        let store = &mut self.store;
        let instance = self
            .linker
            .instantiate_and_start(&mut *store, &self.module)
            .map_err(|error| Gone::while_loading(&error))?;
        if let Ok(begin) = instance.get_typed_func::<(), ()>(&*store, "_initialize") {
            begin
                .call(&mut *store, ())
                .map_err(|error| Gone::while_running(&error))?;
        }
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

    pub fn turn(&mut self, messages: u32, input: &[u8]) -> Result<Vec<Vec<u8>>, Gone> {
        self.run(messages, input).and_then(|answer| {
            if answer.len() <= LIMIT {
                Ok(vec![answer])
            } else {
                split(&answer)
            }
        })
    }

    pub fn tape(&mut self) -> &mut Tape {
        &mut self.store.data_mut().wasi.tape
    }

    fn run(&mut self, messages: u32, input: &[u8]) -> Result<Vec<u8>, Gone> {
        let calls = self.calls.clone();
        let calls = calls.ok_or_else(|| Gone::new(Why::Load, "the plugin was not begun"))?;
        self.tape().turn(messages, input);
        let trap = |error: Error| Gone::while_running(&error);
        let length = u32::try_from(input.len())
            .map_err(|_| Gone::new(Why::Oversize, "the batch is too large"))?;
        self.store
            .set_fuel(FUEL_EACH.saturating_mul(u64::from(messages.max(1))))
            .map_err(|error| Gone::while_loading(&error))?;
        let at = calls.buffer.call(&mut self.store, length).map_err(trap)?;
        calls
            .memory
            .write(&mut self.store, at as usize, input)
            .map_err(|_| Gone::new(Why::Code, "the plugin gave a buffer outside its memory"))?;
        let packed = calls.turn.call(&mut self.store, length).map_err(trap)?;
        let (at, length) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
        calls
            .memory
            .data(&self.store)
            .get(at..at.saturating_add(length))
            .map(<[u8]>::to_vec)
            .ok_or_else(|| Gone::new(Why::Code, "the plugin answered from outside its memory"))
    }

    pub fn take_lines(&mut self) -> Vec<String> {
        self.store.data_mut().wasi.take_lines()
    }
}
