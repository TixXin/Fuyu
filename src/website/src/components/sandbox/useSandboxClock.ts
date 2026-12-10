import { useEffect, useState } from "react";
import { DEMO_TRACKS } from "../../data/sandboxDemo";

export function useSandboxClock() {
  const [focusSec, setFocusSec] = useState(25 * 60);
  const [focusRunning, setFocusRunning] = useState(false);

  const [trackIdx, setTrackIdx] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [progress, setProgress] = useState(24);
  const [lyricIdx, setLyricIdx] = useState(1);

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setProgress((p) => {
        const next = p + 0.8;
        if (next >= 100) {
          setTrackIdx((i) => (i + 1) % DEMO_TRACKS.length);
          setLyricIdx(0);
          return 0;
        }
        return next;
      });
    }, 900);
    return () => window.clearInterval(id);
  }, [playing]);

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setLyricIdx((i) => (i + 1) % 4);
    }, 3400);
    return () => window.clearInterval(id);
  }, [playing]);

  useEffect(() => {
    if (!focusRunning) return;
    const id = window.setInterval(() => {
      setFocusSec((s) => (s > 0 ? s - 1 : 25 * 60));
    }, 1000);
    return () => window.clearInterval(id);
  }, [focusRunning]);

  return {
    focusSec,
    focusRunning,
    setFocusRunning,
    trackIdx,
    setTrackIdx,
    playing,
    setPlaying,
    progress,
    setProgress,
    lyricIdx,
    setLyricIdx,
  };
}
