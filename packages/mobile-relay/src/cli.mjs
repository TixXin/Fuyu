#!/usr/bin/env node
import { createRelayServer } from './relay.mjs';

let relay = null;

async function main() {
  relay = createRelayServer();
  const addr = await relay.listen();
  const metricsAddr = relay.config.metricsPort > 0 ? await relay.listenMetrics() : null;
  const host = typeof addr === 'string' ? addr : addr?.address ?? relay.config.host;
  const port = typeof addr === 'string' ? '' : addr?.port ?? relay.config.port;
  process.stdout.write(
    `${JSON.stringify({
      event: 'relay-started',
      host,
      port,
      wsPath: relay.config.wsPath,
      metricsPort: metricsAddr?.port ?? null,
      official: relay.config.official,
      authMode: relay.getStats().authMode,
      pushEnabled: relay.getStats().pushEnabled,
      push: relay.getStats().push,
    })}\n`,
  );
}

let shuttingDown = false;
async function shutdown(signal) {
  if (shuttingDown) {
    return;
  }
  shuttingDown = true;
  process.stdout.write(`${JSON.stringify({ event: 'relay-stopping', signal })}\n`);
  await relay?.close();
  process.exit(0);
}

process.on('SIGINT', () => void shutdown('SIGINT'));
process.on('SIGTERM', () => void shutdown('SIGTERM'));

main().catch((err) => {
  process.stderr.write(`${JSON.stringify({ event: 'relay-error', message: err?.message ?? 'startup failed' })}\n`);
  process.exit(1);
});
