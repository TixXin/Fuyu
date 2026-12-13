export class SlidingWindowStore {
  constructor(windowMs) {
    this.windowMs = windowMs;
    this.buckets = new Map();
  }

  consume(key, amount, limit, now = Date.now()) {
    let bucket = this.buckets.get(key);
    if (!bucket) {
      bucket = { windowStart: now, prevCount: 0, currCount: 0, lastSeen: now };
      this.buckets.set(key, bucket);
    }

    const elapsed = now - bucket.windowStart;
    if (elapsed >= this.windowMs * 2) {
      bucket.windowStart = now;
      bucket.prevCount = 0;
      bucket.currCount = 0;
    } else if (elapsed >= this.windowMs) {
      bucket.windowStart += this.windowMs;
      bucket.prevCount = bucket.currCount;
      bucket.currCount = 0;
    }

    const weight = Math.max(0, 1 - (now - bucket.windowStart) / this.windowMs);
    const estimate = bucket.prevCount * weight + bucket.currCount;
    bucket.lastSeen = now;

    if (estimate + amount > limit) {
      return false;
    }
    bucket.currCount += amount;
    return true;
  }

  delete(key) {
    this.buckets.delete(key);
  }

  sweep(now = Date.now()) {
    const expiry = this.windowMs * 2;
    for (const [key, bucket] of this.buckets) {
      if (now - bucket.lastSeen > expiry) {
        this.buckets.delete(key);
      }
    }
  }

  clear() {
    this.buckets.clear();
  }
}

export class RateLimiter {
  constructor(config) {
    this.config = config;
    this.ipUpgrades = new SlidingWindowStore(config.rateLimitWindowMs);
    this.ipWake = new SlidingWindowStore(config.rateLimitWindowMs);
    this.peerFrames = new SlidingWindowStore(config.rateLimitWindowMs);
    this.peerBytes = new SlidingWindowStore(config.rateLimitWindowMs);
    this.roomBytes = new SlidingWindowStore(config.rateLimitWindowMs);
    this.ipConnections = new Map();
    this.deviceConnections = new Map();
    this.deviceFrames = new SlidingWindowStore(config.rateLimitWindowMs);
    this.deviceBytes = new SlidingWindowStore(config.rateLimitWindowMs);

    this._sweepTimer = setInterval(() => this.sweep(), Math.min(config.rateLimitWindowMs, 60_000));
    this._sweepTimer.unref();
  }

  allowUpgrade(ip) {
    return this.ipUpgrades.consume(ip, 1, this.config.maxUpgradesPerWindow);
  }

  allowWake(ip) {
    return this.ipWake.consume(ip, 1, this.config.maxWakeRequestsPerWindow);
  }

  acquireConnection(ip) {
    const count = this.ipConnections.get(ip) ?? 0;
    if (count >= this.config.maxConnectionsPerIp) {
      return false;
    }
    this.ipConnections.set(ip, count + 1);
    return true;
  }

  releaseConnection(ip) {
    const count = this.ipConnections.get(ip) ?? 0;
    if (count <= 1) {
      this.ipConnections.delete(ip);
    } else {
      this.ipConnections.set(ip, count - 1);
    }
  }

  acquireDevice(deviceId) {
    const cap = this.config.maxConnectionsPerDevice;
    const count = this.deviceConnections.get(deviceId) ?? 0;
    if (cap > 0 && count >= cap) {
      return false;
    }
    this.deviceConnections.set(deviceId, count + 1);
    return true;
  }

  releaseDevice(deviceId) {
    const count = this.deviceConnections.get(deviceId) ?? 0;
    if (count <= 1) {
      this.deviceConnections.delete(deviceId);
    } else {
      this.deviceConnections.set(deviceId, count - 1);
    }
  }

  consumeFrame(peerKey, roomKey, byteLength, overrides = {}, deviceKey = null) {
    const maxFrames = overrides.maxFramesPerWindow ?? this.config.maxFramesPerWindow;
    const maxBytes = overrides.maxBytesPerWindow ?? this.config.maxBytesPerWindow;
    const now = Date.now();

    if (!this.peerFrames.consume(peerKey, 1, maxFrames, now)) {
      return { allowed: false, reason: 'frame rate limit exceeded', metric: 'frame_rate' };
    }
    if (!this.peerBytes.consume(peerKey, byteLength, maxBytes, now)) {
      return { allowed: false, reason: 'bandwidth limit exceeded', metric: 'bandwidth' };
    }
    if (deviceKey && this.config.official) {
      if (!this.deviceFrames.consume(deviceKey, 1, maxFrames * 2, now)) {
        return { allowed: false, reason: 'frame rate limit exceeded', metric: 'frame_rate' };
      }
      if (!this.deviceBytes.consume(deviceKey, byteLength, maxBytes * 2, now)) {
        return { allowed: false, reason: 'bandwidth limit exceeded', metric: 'bandwidth' };
      }
    }
    if (!this.roomBytes.consume(roomKey, byteLength, maxBytes * 2, now)) {
      return { allowed: false, reason: 'room bandwidth limit exceeded', metric: 'room_bandwidth' };
    }
    return { allowed: true };
  }

  clearPeer(peerKey) {
    this.peerFrames.delete(peerKey);
    this.peerBytes.delete(peerKey);
  }

  clearRoom(roomKey) {
    this.roomBytes.delete(roomKey);
  }

  sweep() {
    const now = Date.now();
    this.ipUpgrades.sweep(now);
    this.ipWake.sweep(now);
    this.peerFrames.sweep(now);
    this.peerBytes.sweep(now);
    this.roomBytes.sweep(now);
    this.deviceFrames.sweep(now);
    this.deviceBytes.sweep(now);
  }

  destroy() {
    clearInterval(this._sweepTimer);
    this.ipUpgrades.clear();
    this.ipWake.clear();
    this.peerFrames.clear();
    this.peerBytes.clear();
    this.roomBytes.clear();
    this.ipConnections.clear();
    this.deviceConnections.clear();
    this.deviceFrames.clear();
    this.deviceBytes.clear();
  }
}
