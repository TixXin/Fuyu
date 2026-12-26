use app_system_base::{Error, Result};
use windows::{
    Win32::System::Performance::{
        PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
        PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
        PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    },
    core::{PCWSTR, w},
};

pub(super) const ZONES: PCWSTR = w!(r"\Thermal Zone Information(*)\High Precision Temperature");
pub(super) const ENGINES: PCWSTR = w!(r"\GPU Engine(*)\Utilization Percentage");
pub(super) const MEMORY: PCWSTR = w!(r"\GPU Adapter Memory(*)\Dedicated Usage");

pub(super) struct Counters {
    query: PDH_HQUERY,
    all: Vec<PDH_HCOUNTER>,
}

unsafe impl Send for Counters {}

impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn done(status: u32) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::failed(format!(
            "Windows keeps no such count ({status:#x})"
        )))
    }
}

impl Counters {
    pub(super) fn open(paths: &[PCWSTR]) -> Result<Self> {
        let mut query = PDH_HQUERY::default();
        done(unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) })?;
        let mut counters = Self {
            query,
            all: Vec::new(),
        };
        for path in paths {
            let mut counter = PDH_HCOUNTER::default();
            done(unsafe { PdhAddEnglishCounterW(query, *path, 0, &mut counter) })?;
            counters.all.push(counter);
        }
        Ok(counters)
    }

    pub(super) fn collect(&self) -> Result<()> {
        done(unsafe { PdhCollectQueryData(self.query) })
    }

    pub(super) fn values(&self, at: usize) -> Vec<(String, f64)> {
        let Some(counter) = self.all.get(at) else {
            return Vec::new();
        };
        let (mut bytes, mut count) = (0u32, 0u32);
        let read = |bytes: &mut u32, count: &mut u32, into| unsafe {
            PdhGetFormattedCounterArrayW(*counter, PDH_FMT_DOUBLE, bytes, count, into)
        };
        if read(&mut bytes, &mut count, None) != PDH_MORE_DATA {
            return Vec::new();
        }
        let mut table = vec![0u64; (bytes as usize).div_ceil(size_of::<u64>())];
        let rows = table.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if read(&mut bytes, &mut count, Some(rows)) != 0 {
            return Vec::new();
        }
        let rows = unsafe { std::slice::from_raw_parts(rows, count as usize) };
        let good = rows.iter().filter(|row| {
            matches!(
                row.FmtValue.CStatus,
                PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
            )
        });
        good.map(|row| {
            let name = unsafe { row.szName.to_string() }.unwrap_or_default();
            (name, unsafe { row.FmtValue.Anonymous.doubleValue })
        })
        .collect()
    }
}
