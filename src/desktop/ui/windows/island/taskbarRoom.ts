export const TASKBAR_ICON_WIDTH = 44;
export const TASKBAR_BAR_FLOOR = 160;
export const TASKBAR_ROOM_SLACK = 24;

const ROOM_STEP = 8;
const ROOM_CAP = 640;

export type TaskbarFit = { room: number | null; iconNeed: number | null };

export const FREE_FIT: TaskbarFit = { room: null, iconNeed: null };

export function holdTaskbarRoom(held: number | null, measured: number): number {
  const next = Math.floor(Math.min(measured, ROOM_CAP) / ROOM_STEP) * ROOM_STEP;
  if (held === null || measured < held || next >= Math.min(ROOM_CAP, held + TASKBAR_ROOM_SLACK)) return next;
  return held;
}

export function fitTaskbar(previous: TaskbarFit, measured: number | null, natural: number): TaskbarFit {
  if (measured === null || measured <= 0) return previous.room === null && previous.iconNeed === null ? previous : FREE_FIT;
  const room = holdTaskbarRoom(previous.room, measured);
  const need = Math.min(natural, TASKBAR_BAR_FLOOR);
  const stays = previous.iconNeed !== null && measured < previous.iconNeed + TASKBAR_ROOM_SLACK;
  const iconNeed = stays ? previous.iconNeed : room < need ? need : null;
  return room === previous.room && iconNeed === previous.iconNeed ? previous : { room, iconNeed };
}
