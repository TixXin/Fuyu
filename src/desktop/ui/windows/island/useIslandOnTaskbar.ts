import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getIslandTaskbar, listenIslandTaskbar, type IslandTaskbar } from "../../lib/settings/api";

export type IslandOnTaskbar = { docked: boolean; placed: boolean; light: boolean; lift: number; roomLeft: number; roomRight: number; room: number };

const OFF: IslandOnTaskbar = { docked: false, placed: false, light: false, lift: 0, roomLeft: 0, roomRight: 0, room: 0 };
const UNPLACED: IslandOnTaskbar = { ...OFF, docked: true };

function size(value: number | undefined): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.max(0, value) : 0;
}

function same(a: IslandOnTaskbar, b: IslandOnTaskbar): boolean {
  return a.docked === b.docked && a.placed === b.placed && a.light === b.light && a.lift === b.lift && a.roomLeft === b.roomLeft && a.roomRight === b.roomRight && a.room === b.room;
}

function read(taskbar: IslandTaskbar | null): IslandOnTaskbar {
  if (taskbar?.docked !== true) return OFF;
  if (!taskbar.placed) return UNPLACED;
  return { docked: true, placed: true, light: taskbar.light === true, lift: size(taskbar.lift), roomLeft: size(taskbar.roomLeft), roomRight: size(taskbar.roomRight), room: size(taskbar.room) };
}

export function useIslandOnTaskbar(): IslandOnTaskbar {
  const [onTaskbar, setOnTaskbar] = useState(OFF);

  useEffect(() => {
    if (!isTauri()) return;
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    const apply = (next: IslandTaskbar | null) => {
      const value = read(next);
      setOnTaskbar((current) => (same(current, value) ? current : value));
    };
    void listenIslandTaskbar(apply)
      .then((nextUnlisten) => {
        if (didCancel) {
          nextUnlisten();
          return;
        }
        unlisten = nextUnlisten;
        return getIslandTaskbar().then((next) => {
          if (!didCancel) apply(next);
        });
      })
      .catch((error) => {
        console.error("Failed to track the island on the taskbar", error);
      });
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  return onTaskbar;
}
