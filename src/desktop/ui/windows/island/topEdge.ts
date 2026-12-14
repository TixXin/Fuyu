import { isTauri } from "@tauri-apps/api/core";
import {
  getIslandBottomTuckClipped,
  getIslandEdge,
  getIslandStageAlign,
  getIslandTopTuckClipped,
  listenIslandBottomTuckClipped,
  listenIslandEdge,
  listenIslandStageAlign,
  listenIslandTopTuckClipped,
  type IslandEdge,
  type IslandStageAlign,
} from "./api.ts";
import { applyStageAlignToStyle } from "./stageAlign.ts";
import "./IslandTopEdge.css";
import "./IslandBottomEdge.css";
import "./IslandTaskbar.css";
import { getIslandTaskbar, listenIslandTaskbar, type IslandTaskbar } from "../../lib/settings/api";

function applyEdge(edge: IslandEdge | null) {
  document.documentElement.dataset.islandTopEdge = edge === "top" ? "attached" : "detached";
  document.documentElement.dataset.islandEdge = edge ?? "none";
}

function applyTopTuckClipped(clipped: boolean) {
  document.documentElement.dataset.islandTopTuckClipped = clipped ? "true" : "false";
}

function applyBottomTuckClipped(clipped: boolean) {
  document.documentElement.dataset.islandBottomTuckClipped = clipped ? "true" : "false";
}

export function applyStageAlign(align: IslandStageAlign | null) {
  applyStageAlignToStyle(document.documentElement.style, align);
}

function applyTaskbar(taskbar: IslandTaskbar | null) {
  document.documentElement.dataset.islandTaskbar = taskbar?.docked && taskbar.placed ? "placed" : "none";
}

export function trackIslandTopEdge() {
  if (!isTauri()) return;

  void listenIslandTaskbar(applyTaskbar)
    .then(() => getIslandTaskbar())
    .then(applyTaskbar)
    .catch((error) => {
      console.error("Failed to track the island on the taskbar", error);
    });

  void listenIslandEdge(applyEdge)
    .then(() => getIslandEdge())
    .then(applyEdge)
    .catch((error) => {
      console.error("Failed to track the island top edge", error);
    });

  void listenIslandTopTuckClipped(applyTopTuckClipped)
    .then(() => getIslandTopTuckClipped())
    .then(applyTopTuckClipped)
    .catch((error) => {
      console.error("Failed to track the island top tuck clipping", error);
    });

  void listenIslandBottomTuckClipped(applyBottomTuckClipped)
    .then(() => getIslandBottomTuckClipped())
    .then(applyBottomTuckClipped)
    .catch((error) => {
      console.error("Failed to track the island bottom tuck clipping", error);
    });

  void listenIslandStageAlign(applyStageAlign)
    .then(() => getIslandStageAlign())
    .then(applyStageAlign)
    .catch((error) => {
      console.error("Failed to track the island stage alignment", error);
    });
}
