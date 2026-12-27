use std::{io, path::Path};

use crate::backup::{Backups, Reason, Trouble, files, scan, store::SPARE};

use super::{Plan, kept};

pub(crate) const CHECKPOINT: &str = "before-install.json";

fn data(plan: &Plan) -> Result<&Path, Trouble> {
    let data = plan.work.parent().ok_or(Trouble::Missing)?;
    if Backups::new(data, &|_| Ok(0)).restoring()? || files::is_there(&data.join("moving.json"))? {
        return Err(Trouble::Refused("请先完成恢复或搬家 / Finish restoring or moving the data first".into()));
    }
    Ok(data)
}

fn room_for(bytes: u64, free: u64) -> Result<(), Trouble> {
    let short = bytes.saturating_add(SPARE).saturating_sub(free);
    if short > 0 { Err(Trouble::NoRoom { short }) } else { Ok(()) }
}

pub fn preflight(plan: &Plan, room: &dyn Fn(&Path) -> io::Result<u64>) -> Result<(), Trouble> {
    let data = data(plan)?;
    let scene = scan::scan(data)?;
    if let Some(name) = scene.odd.first() {
        return Err(Trouble::Refused(name.clone()));
    }
    let files = scene.files.values().copied().fold(0u64, u64::saturating_add);
    let unkept = Backups::new(data, room).unkept_bytes(&scene)?;
    let previous = kept::bytes(plan)?;
    let installer = std::fs::metadata(&plan.installer)?.len();
    let install = previous.max(installer);
    room_for(install, room(&plan.install)?)?;
    let needed = previous
        .saturating_add(unkept)
        .saturating_add(files.saturating_mul(3))
        .saturating_add(install);
    room_for(needed, room(data)?)
}

pub fn checkpoint(plan: &Plan, room: &dyn Fn(&Path) -> io::Result<u64>) -> Result<(), Trouble> {
    let result = save_checkpoint(plan, room);
    if let Err(error) = &result {
        let short = match error {
            Trouble::NoRoom { short } => *short,
            _ => 0,
        };
        let _ = std::fs::write(plan.work.join(super::resume::SHORT), short.to_string());
    }
    result
}

fn save_checkpoint(plan: &Plan, room: &dyn Fn(&Path) -> io::Result<u64>) -> Result<(), Trouble> {
    let backups = Backups::new(data(plan)?, room);
    let name = backups.make(&plan.to, Reason::Update, None)?;
    if !backups.list().iter().any(|backup| backup.name == name && backup.left_out.is_empty()) {
        return Err(Trouble::Refused("备份不完整 / Incomplete backup".into()));
    }
    backups.verify_backup(&name)?;
    files::write(&plan.work.join(CHECKPOINT), &(plan.made_ms, &plan.to, name))?;
    Ok(())
}

pub(super) fn saved(plan: &Plan) -> io::Result<Option<String>> {
    let marked = files::read::<(i64, String, String)>(&plan.work.join(CHECKPOINT))?;
    Ok(marked.filter(|(at, version, _)| *at == plan.made_ms && *version == plan.to).map(|(_, _, name)| name))
}
