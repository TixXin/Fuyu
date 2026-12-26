use std::sync::{Arc, Mutex, PoisonError};

/// 同一次采样。unix_ms 是 UTC 时刻，local_ms 只用来拆本地日期和钟点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub unix_ms: u64,
    pub local_ms: i64,
    pub utc_offset_minutes: i32,
}

#[derive(Debug, Default)]
struct Reading {
    fixed: Option<u64>,
    offset: i32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Clock(Arc<Mutex<Reading>>);

impl Clock {
    pub fn set(&self, ms: u64) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).fixed = Some(ms);
    }

    pub fn offset(&self, minutes: i32) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).offset = minutes;
    }

    pub fn minutes(&self) -> i32 {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).offset
    }

    pub fn update(&self, bytes: &[u8]) {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Sample {
            #[serde(rename = "unixMs")]
            _unix_ms: i64,
            utc_offset_minutes: i32,
        }
        if let Ok(Sample { utc_offset_minutes, .. }) = serde_json::from_slice(bytes) {
            self.offset(utc_offset_minutes);
        }
    }

    pub fn time(&self) -> Time {
        let reading = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let unix_ms = reading.fixed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
        });
        let utc_offset_minutes = reading.offset;
        let local_ms = i64::try_from(unix_ms).unwrap_or(i64::MAX).saturating_add(i64::from(utc_offset_minutes) * 60_000);
        Time { unix_ms, local_ms, utc_offset_minutes }
    }
}
