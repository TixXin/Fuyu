export const FIXED_ZONE_MS = 5 * 60_000;
export const FIXED_ZONE_LOAD_SPREAD = 25;

export interface FixedZoneStore {
  load(): number | null;
  save(value: number | null): void;
}

export const MEMORY_ZONE_STORE: FixedZoneStore = { load: () => null, save: () => {} };

export class ThermalZoneGuard {
  private value: number | null = null;
  private since = 0;
  private low = 0;
  private high = 0;
  private fixed = false;
  private remembered: number | null;
  private readonly store: FixedZoneStore;

  constructor(store: FixedZoneStore = MEMORY_ZONE_STORE) {
    this.store = store;
    this.remembered = store.load();
  }

  live(value: number, load: number, at: number): boolean {
    if (value !== this.value) {
      this.value = value;
      this.since = at;
      this.low = load;
      this.high = load;
      this.fixed = value === this.remembered;
      if (!this.fixed && this.remembered !== null) this.remember(null);
      return !this.fixed;
    }
    this.low = Math.min(this.low, load);
    this.high = Math.max(this.high, load);
    if (!this.fixed && at - this.since >= FIXED_ZONE_MS && this.high - this.low >= FIXED_ZONE_LOAD_SPREAD) {
      this.fixed = true;
      this.remember(value);
    }
    return !this.fixed;
  }

  private remember(value: number | null): void {
    this.remembered = value;
    this.store.save(value);
  }
}
