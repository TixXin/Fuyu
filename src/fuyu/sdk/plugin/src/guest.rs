use fuyu_api::{Inbound, read_batch};

use crate::{Plugin, Runtime};

/// `export!` 背后的那一份：收消息的缓冲区和回消息的缓冲区。
pub struct Guest<P: Plugin> {
    runtime: Runtime<P>,
    input: Vec<u8>,
    output: Vec<u8>,
}

impl<P: Plugin> Default for Guest<P> {
    fn default() -> Self {
        Self { runtime: Runtime::default(), input: Vec::new(), output: Vec::new() }
    }
}

impl<P: Plugin> Guest<P> {
    /// 给主程序一块放消息的地方。
    pub fn buffer(&mut self, length: usize) -> *mut u8 {
        self.input.clear();
        self.input.resize(length, 0);
        self.input.as_mut_ptr()
    }

    /// 处理缓冲区里的一批。返回值高 32 位是回信的地址，低 32 位是长度。
    pub fn turn(&mut self, length: usize) -> u64 {
        let batch = read_batch::<Inbound>(self.input.get(..length).unwrap_or_default());
        let out = self.runtime.turn(batch);
        self.output = serde_json::to_vec(&out).unwrap_or_else(|_| b"[]".to_vec());
        ((self.output.as_ptr() as u64) << 32) | self.output.len() as u64
    }
}
