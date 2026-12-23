import type { NetworkReading, Reading } from "../protocol.ts";

export class HeldNetwork {
  private held: Reading<NetworkReading> | null = null;

  get waiting(): boolean {
    return this.held !== null;
  }

  hold(reading: Reading<NetworkReading>): void {
    if (reading.status === "ok") this.held = reading;
  }

  drop(): void {
    this.held = null;
  }

  shown(reading: Reading<NetworkReading>): Reading<NetworkReading> {
    if (reading.status !== "pending") this.held = null;
    return this.held ?? reading;
  }
}
