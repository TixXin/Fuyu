import { createServer } from 'node:http';
import { parseRequestUrl, rejectBadTarget, sendJson } from './http.mjs';
import { guardSocket } from './ws.mjs';

const REASONS = new Set([
  'busy',
  'ip_connections',
  'ip_upgrades',
  'room_capacity',
  'room_full',
  'device_limit',
  'frame_rate',
  'bandwidth',
  'room_bandwidth',
  'auth',
  'idle',
  'bad_join',
  'push_ip_rate',
  'push_device_rate',
  'push_room_rate',
  'push_device_daily',
]);

export function createMetrics() {
  const rejects = new Map();
  const push = new Map();
  const plain = new Map();

  return {
    reject(reason) {
      const key = REASONS.has(reason) ? reason : 'other';
      rejects.set(key, (rejects.get(key) ?? 0) + 1);
    },
    pushResult(platform, result) {
      const key = `${platform === 'apns' || platform === 'fcm' ? platform : 'webhook'}|${result}`;
      push.set(key, (push.get(key) ?? 0) + 1);
    },
    inc(name) {
      plain.set(name, (plain.get(name) ?? 0) + 1);
    },
    snapshot() {
      return {
        rejects: Object.fromEntries(rejects),
        push: Object.fromEntries(push),
        counters: Object.fromEntries(plain),
      };
    },
  };
}

export function renderPrometheus(metrics, gauges) {
  const snap = metrics.snapshot();
  const lines = [];
  const gauge = (name, help, value) => {
    lines.push(`# HELP ${name} ${help}`, `# TYPE ${name} gauge`, `${name} ${value}`);
  };
  gauge('fuyu_relay_rooms', 'Rooms with at least one peer', gauges.rooms);
  gauge('fuyu_relay_connections', 'Open websocket connections', gauges.connections);
  gauge('fuyu_relay_connections_max', 'Configured connection cap, 0 means none', gauges.maxConnections);
  gauge('fuyu_relay_rooms_max', 'Configured room cap', gauges.maxRooms);
  gauge('fuyu_relay_uptime_seconds', 'Seconds since start', gauges.uptimeSec);
  gauge('fuyu_relay_memory_rss_bytes', 'Resident set size', gauges.rssBytes);
  gauge('fuyu_relay_memory_heap_used_bytes', 'V8 heap in use', gauges.heapUsedBytes);
  gauge('fuyu_relay_cpu_seconds', 'CPU seconds used since start', gauges.cpuSeconds);
  lines.push('# HELP fuyu_relay_rejected_total Refused connections, frames and requests by reason', '# TYPE fuyu_relay_rejected_total counter');
  for (const [reason, count] of Object.entries(snap.rejects)) {
    lines.push(`fuyu_relay_rejected_total{reason="${reason}"} ${count}`);
  }
  lines.push('# HELP fuyu_relay_push_total Push wakes by platform and result', '# TYPE fuyu_relay_push_total counter');
  for (const [key, count] of Object.entries(snap.push)) {
    const [platform, result] = key.split('|');
    lines.push(`fuyu_relay_push_total{platform="${platform}",result="${result}"} ${count}`);
  }
  for (const [name, count] of Object.entries(snap.counters)) {
    lines.push(`# TYPE fuyu_relay_${name}_total counter`, `fuyu_relay_${name}_total ${count}`);
  }
  return `${lines.join('\n')}\n`;
}

export function createMetricsServer(read, renderText) {
  const srv = createServer((req, res) => {
    const url = parseRequestUrl(req.url);
    if (!url) {
      rejectBadTarget(res);
      return;
    }
    if (req.method !== 'GET') {
      sendJson(res, 405, { ok: false, code: 'METHOD_NOT_ALLOWED' });
      return;
    }
    if (url.pathname === '/metrics') {
      if (res.destroyed || res.writableEnded) return;
      const payload = renderText();
      res.writeHead(200, { 'content-type': 'text/plain; version=0.0.4; charset=utf-8', 'content-length': Buffer.byteLength(payload), 'cache-control': 'no-store' });
      res.end(payload);
      return;
    }
    if (url.pathname === '/metrics.json') {
      sendJson(res, 200, read());
      return;
    }
    sendJson(res, 404, { ok: false, code: 'NOT_FOUND' });
  });
  srv.on('connection', guardSocket);
  srv.on('clientError', (_err, socket) => {
    guardSocket(socket);
    if (!socket.destroyed) socket.destroy();
  });
  return srv;
}
