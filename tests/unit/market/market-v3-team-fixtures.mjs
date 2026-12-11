import { DAY, iso, makeKey, signDoc, textRes } from "./market-v3-fixtures.mjs";

export function makeTeam(world, { host = "acme", name = "Acme" } = {}) {
  const indexKey = makeKey();
  const revokeKey = makeKey();
  const indexUrl = `https://${host}.example/index.v3.json`;
  const revokedUrl = `https://${host}.example/revoked.v3.json`;
  const publish = (serial, plugins, { signer = indexKey, extra = {}, mutate } = {}) => {
    const doc = {
      format: 3,
      serial,
      generatedAt: iso(world.clock.now - 60_000),
      expires: iso(world.clock.now + 6 * DAY),
      ...extra,
      plugins: plugins.map(({ name: pluginName, versions, publisher, curation }) => ({
        name: pluginName,
        publisher: publisher ?? { github: pluginName.slice(1).split("/")[0], official: false },
        ...(curation ? { curation } : {}),
        authorKeys: [world.author.entry],
        versions,
      })),
    };
    mutate?.(doc);
    const signed = signDoc(doc, signer.privateKey);
    world.routes.set(indexUrl, () => textRes(signed.text));
    world.routes.set(`${indexUrl}.sig`, () => textRes(signed.sigText));
  };
  const revoke = (serial, entries) => {
    const signed = signDoc({ format: 3, serial, generatedAt: iso(world.clock.now - DAY), expires: iso(world.clock.now + 30 * DAY), entries, withdrawn: [] }, revokeKey.privateKey);
    world.routes.set(revokedUrl, () => textRes(signed.text));
    world.routes.set(`${revokedUrl}.sig`, () => textRes(signed.sigText));
  };
  const input = (extra = {}) => ({ name, indexUrl, indexPublicKey: indexKey.entry.publicKey, revokedUrl, revocationPublicKey: revokeKey.entry.publicKey, ...extra });
  const add = () => world.market.addSource({ ...input(), confirmKeyId: indexKey.entry.keyId });
  return { id: `team-${indexKey.entry.keyId}`, name, indexKey, revokeKey, indexUrl, publish, revoke, input, add };
}
