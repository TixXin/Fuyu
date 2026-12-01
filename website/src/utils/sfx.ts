let audioCtx: AudioContext | null = null;
let sfxEnabled = true;

function getCtx(): AudioContext | null {
  if (!sfxEnabled || typeof window === "undefined") return null;
  if (!audioCtx) {
    const Ctor =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctor) return null;
    audioCtx = new Ctor();
  }
  if (audioCtx.state === "suspended") {
    void audioCtx.resume();
  }
  return audioCtx;
}

export function setSfxEnabled(enabled: boolean): void {
  sfxEnabled = enabled;
}

export function isSfxEnabled(): boolean {
  return sfxEnabled;
}

function playTone(
  freq: number,
  duration: number,
  type: OscillatorType = "sine",
  gainPeak = 0.045,
  freqEnd?: number,
  delay = 0,
): void {
  const ctx = getCtx();
  if (!ctx) return;
  const now = ctx.currentTime + delay;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(freq, now);
  if (freqEnd !== undefined) {
    osc.frequency.exponentialRampToValueAtTime(Math.max(40, freqEnd), now + duration);
  }
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(gainPeak, now + 0.014);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);
  osc.connect(gain);
  gain.connect(ctx.destination);
  osc.start(now);
  osc.stop(now + duration + 0.02);
}

export const sfx = {
  click(): void {
    playTone(680, 0.055, "triangle", 0.032, 420);
  },
  expand(): void {
    playTone(340, 0.14, "sine", 0.04, 620);
    playTone(680, 0.16, "sine", 0.024, 920, 0.04);
  },
  collapse(): void {
    playTone(540, 0.11, "sine", 0.032, 260);
  },
  approve(): void {
    playTone(523.25, 0.14, "sine", 0.045);
    playTone(659.25, 0.16, "sine", 0.042, undefined, 0.06);
    playTone(783.99, 0.24, "sine", 0.04, undefined, 0.12);
  },
  deny(): void {
    playTone(310, 0.12, "sawtooth", 0.022, 220);
    playTone(220, 0.18, "triangle", 0.028, 150, 0.08);
  },
  ping(): void {
    playTone(880, 0.18, "sine", 0.034, 1320);
  },
};
