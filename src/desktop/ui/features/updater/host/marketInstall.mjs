import { readFileSync } from "node:fs";
import { join } from "node:path";
import { compareVersions, revocationOf, selectVersions, verifyVersionSignature } from "../../../../../../packages/plugin-market/src/index.mjs";
import { commitStaged, discardStaged, inspectPackage as inspectFuyuPackage, stagePackage } from "../../../../../../packages/plugin-cli/src/installer.mjs";
import { sha256Hex } from "../../../../../../packages/plugin-manifest/src/index.mjs";
import { betaOf } from "./marketBeta.mjs";
import { newCapabilities, capabilitiesOf } from "./marketCapabilities.mjs";
import { planOfflinePackageBatch, planRequiredDependencies } from "./marketDependencies.mjs";
import { installedSignatureRecord, repositoryOfManifest, verifyManualPackageSignature } from "./marketPackageSignature.mjs";
import { OFFICIAL_SOURCE_ID, originOf, pinIdOf, pinsAfter, sourceIdOfPlugin } from "./marketSourcePins.mjs";
import { DOWNLOAD_STAGES } from "./marketSources.mjs";
import { decodeBase64, detectTrustChange, isObject, marketError, readInstalledPackages, readState, readVerifiedCachedIndex, readYmlEntries, resolvePinnedAuthor, writeState } from "./marketStore.mjs";

export const PACKAGE_TIMEOUT_MS = 120 * 1000;
export const PACKAGE_STALL_TIMEOUT_MS = 15 * 1000;
export const PROGRESS_EVERY_MS = 100;
export const MAX_OFFLINE_BATCH_FILES = 32;

function progressReporter(onProgress, steps, now) {
  if (typeof onProgress !== "function") return null;
  let sentAt = 0;
  return (index, phase, received = 0, force = true) => {
    const at = now();
    if (!force && at - sentAt < PROGRESS_EVERY_MS) return;
    sentAt = at;
    const { pluginEntry, versionEntry } = steps[index];
    const total = Number.isSafeInteger(versionEntry.size) && versionEntry.size > 0 ? versionEntry.size : null;
    try {
      onProgress({ plugin: pluginEntry.name, version: versionEntry.version, step: index + 1, steps: steps.length, phase, received, total });
    } catch {
      return;
    }
  };
}

export function createMarketInstaller({ pluginsDir, appVersion, platform, downloader }) {
  const verifyMarketStep = (pluginEntry, versionEntry) => {
    if (!versionEntry.platforms?.includes(platform)) {
      throw marketError("unsupported-platform", `${pluginEntry.name}@${versionEntry.version} does not support ${platform}`);
    }
    const official = pluginEntry.publisher?.official === true;
    const unreviewed = Boolean(originOf(pluginEntry));
    const keyId = official ? null : verifyVersionSignature(pluginEntry, versionEntry);
    if (!official && !keyId) {
      throw marketError("bad-author-signature", `Author signature verification failed for ${pluginEntry.name}@${versionEntry.version}`);
    }
    return { pluginEntry, versionEntry, official, unreviewed, keyId };
  };

  const downloadAndInstallSteps = async (steps, revocations, trustedAuthors, checkStaged = null, { onProgress = null, starting = false, now = Date.now, trusted = undefined } = {}) => {
    const report = progressReporter(onProgress, steps, now);
    const downloaded = [];
    for (const [index, step] of steps.entries()) {
      const label = `${step.pluginEntry.name}@${step.versionEntry.version}`;
      const onBytes = report ? (received) => report(index, "download", received, received === 0) : undefined;
      const buf = await downloader.run(step.versionEntry.url, async (source) => {
        const res = await source.get(step.versionEntry.url, { timeoutMs: PACKAGE_TIMEOUT_MS, stallTimeoutMs: PACKAGE_STALL_TIMEOUT_MS, as: "bytes", onProgress: onBytes });
        if (res.missing) throw marketError("network", "answered 404");
        const sha256 = sha256Hex(res.bytes);
        if (typeof step.versionEntry.sha256 !== "string" || sha256 !== step.versionEntry.sha256.toLowerCase()) {
          throw marketError("bad-sha256", `Package SHA-256 mismatch: expected ${step.versionEntry.sha256}, got ${sha256}`);
        }
        return res.bytes;
      }, label, { stage: DOWNLOAD_STAGES.PACKAGE });
      report?.(index, "download", buf.length);
      downloaded.push({ ...step, buf });
    }
    const staged = [];
    try {
      for (const [index, item] of downloaded.entries()) {
        report?.(index, "install");
        staged.push(stagePackage(item.buf, {
          dir: pluginsDir,
          source: "market",
          official: item.official,
          unreviewed: item.unreviewed === true,
          ...(trusted === true && item.unreviewed === true ? { trusted: true } : {}),
          appVersion,
          expectedSha256: item.versionEntry.sha256,
          expectedName: item.pluginEntry.name,
          expectedVersion: item.versionEntry.version,
          revocations,
        }));
        if (checkStaged) checkStaged(staged[staged.length - 1]);
      }
    } catch (error) {
      discardStaged(staged);
      throw error;
    }
    const installed = commitStaged(pluginsDir, staged);
    if (starting) report?.(steps.length - 1, "start");
    const nextTrusted = { ...trustedAuthors };
    for (const item of downloaded) {
      nextTrusted[item.pluginEntry.name] = {
        keyId: item.official ? null : (item.versionEntry.authorSignature?.keyId ?? item.keyId),
        repository: item.versionEntry.repository,
      };
    }
    return { lastInstalled: installed[installed.length - 1], trustedAuthors: nextTrusted };
  };

  const runSilentAutoUpdates = async ({ doc, revocations, trustedAuthors, revokedDisabled = {}, beta = {}, now, pins = {}, docFor = null, privateOnly = false }) => {
    const installedList = readInstalledPackages(pluginsDir);
    const installedById = new Map(installedList.map((item) => [item.id, item]));
    let nextTrusted = { ...trustedAuthors };
    let nextPins = { ...pins };
    const nextRevokedDisabled = { ...revokedDisabled };
    const upgraded = [];

    for (const inst of installedList) {
      if (inst.source !== "market") continue;
      const pinId = pinIdOf(nextPins, inst.id);
      if (privateOnly === (pinId === OFFICIAL_SOURCE_ID)) continue;
      const sourceDoc = privateOnly ? docFor?.(pinId) : doc;
      if (!sourceDoc) continue;
      const revRecord = nextRevokedDisabled[inst.id] ?? null;
      const revokedNow = revocationOf(revocations, inst.id, inst.version)?.level === "disable";
      const recoverFromRevocation = !inst.enabled && revokedNow && revRecord?.wasEnabled === true;
      if (!inst.enabled && !recoverFromRevocation) continue;
      const pluginEntry = sourceDoc.plugins.find((item) => item.name === inst.id);
      if (!pluginEntry || sourceIdOfPlugin(pluginEntry) !== pinId) continue;
      const selected = selectVersions(pluginEntry, { fuyuVersion: appVersion, platform, now, installed: inst.version, revocations, prerelease: betaOf({ beta }, inst.id) });
      const candidate = selected.autoUpdate?.entry ?? null;
      if (!candidate || compareVersions(candidate.version, inst.version) <= 0) continue;
      const pin = resolvePinnedAuthor(pluginEntry, inst.version, nextTrusted);
      if (detectTrustChange(pluginEntry, candidate, pin) !== null) continue;
      if (newCapabilities(inst.capabilities, candidate.manifest)) continue;

      try {
        const depPlan = planRequiredDependencies({ doc: sourceDoc, rootName: pluginEntry.name, rootEntry: candidate, installedById, appVersion, platform, now, revocations, strict: true, pins: nextPins });
        const unsafeDep = depPlan.some((dep) => {
          const depInst = installedById.get(dep.name);
          if (!depInst || newCapabilities(depInst.capabilities, dep.entry.manifest)) return true;
          return detectTrustChange(dep.plugin, dep.entry, resolvePinnedAuthor(dep.plugin, depInst.version, nextTrusted)) !== null;
        });
        if (unsafeDep) continue;
        const steps = [...depPlan.map((dep) => verifyMarketStep(dep.plugin, dep.entry)), verifyMarketStep(pluginEntry, candidate)];
        const res = await downloadAndInstallSteps(steps, revocations, nextTrusted, (staged) => {
          if (newCapabilities(installedById.get(staged.id)?.capabilities, staged.confirmation)) {
            throw marketError("new-capabilities", `${staged.id}@${staged.version} would do more than the installed version (new Node modules, sites or replaced services)`);
          }
        });
        nextTrusted = res.trustedAuthors;
        nextPins = pinsAfter(nextPins, steps);
        for (const step of steps) {
          const from = installedById.get(step.pluginEntry.name)?.version;
          if (from && from !== step.versionEntry.version) {
            upgraded.push({ name: step.pluginEntry.name, displayName: step.versionEntry.manifest?.displayName, from, to: step.versionEntry.version });
          }
          delete nextRevokedDisabled[step.pluginEntry.name];
          installedById.set(step.pluginEntry.name, {
            id: step.pluginEntry.name,
            version: step.versionEntry.version,
            source: "market",
            official: step.official,
            enabled: true,
            capabilities: capabilitiesOf(step.versionEntry.manifest),
          });
        }
      } catch {
        continue;
      }
    }
    return { upgraded, trustedAuthors: nextTrusted, revokedDisabled: nextRevokedDisabled, pins: nextPins };
  };

  return { verifyMarketStep, downloadAndInstallSteps, runSilentAutoUpdates };
}

export function createOfflineBatchInstaller({ dataDir, pluginsDir, appVersion, trust, nowFn, announceInstalled }) {
  const parseEntries = (files, state, doc) => {
    if (!Array.isArray(files) || files.length === 0) throw marketError("bad-params", "files must be a non-empty array");
    if (files.length > MAX_OFFLINE_BATCH_FILES) throw marketError("too-many-files", `Cannot process more than ${MAX_OFFLINE_BATCH_FILES} .fuyu packages at once`);
    const ymlEntries = readYmlEntries(join(pluginsDir, "plugins.yml"));
    return files.map((file, index) => {
      const fileName = typeof file?.fileName === "string" && file.fileName.trim() ? file.fileName.trim() : `package-${index + 1}.fuyu`;
      try {
        if (!isObject(file) || typeof file.base64 !== "string") throw marketError("bad-params", `Package #${index + 1} is missing base64 data`);
        const buf = decodeBase64(file.base64);
        const { manifest, signature } = verifyManualPackageSignature({ buf, trust, doc, trustedAuthors: state.trustedAuthors });
        const inspected = inspectFuyuPackage(buf, { source: "manual", allowManual: true, appVersion, official: signature.officialScope });
        const fuyu = isObject(inspected.manifest?.fuyu) ? inspected.manifest.fuyu : {};
        const alreadyTrusted = signature.status !== "verified-market" && ymlEntries.get(inspected.id)?.trusted === true;
        return {
          index,
          fileName,
          ok: true,
          buf,
          manifest,
          expectedSha256: typeof file.expectedSha256 === "string" ? file.expectedSha256 : undefined,
          trusted: file.trusted === true,
          id: inspected.id,
          version: inspected.version,
          sha256: inspected.sha256,
          requires: isObject(fuyu.requires) ? fuyu.requires : {},
          signature,
          confirmation: {
            ...inspected.confirmation,
            unreviewed: signature.status !== "verified-market",
            official: signature.officialScope && signature.status === "verified-market",
            network: Array.isArray(fuyu.network) ? [...fuyu.network] : [],
            ...(alreadyTrusted ? { alreadyTrusted: true } : {}),
          },
        };
      } catch (error) {
        return {
          index,
          fileName,
          ok: false,
          code: typeof error?.code === "string" ? error.code : "invalid-package",
          message: String(error?.message ?? error),
        };
      }
    });
  };

  const inspectPackages = async (params) => {
    if (!isObject(params)) throw marketError("bad-params", "inspectPackages expects { files }");
    const state = readState(dataDir);
    const { doc } = readVerifiedCachedIndex(dataDir, trust, nowFn());
    const parsed = parseEntries(params.files, state, doc);
    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const plan = planOfflinePackageBatch(parsed, installedById);

    const items = parsed.map((entry) => {
      if (!entry.ok) return { index: entry.index, fileName: entry.fileName, ok: false, code: entry.code, message: entry.message };
      const missingDependencies = plan.missingByPlugin.get(entry.id) ?? [];
      const satisfiedByBatch = plan.batchDepsByPlugin.get(entry.id) ?? [];
      return {
        index: entry.index,
        fileName: entry.fileName,
        ok: true,
        id: entry.id,
        version: entry.version,
        sha256: entry.sha256,
        signature: entry.signature,
        confirmation: { ...entry.confirmation, ...(missingDependencies.length > 0 ? { requiredPlugins: missingDependencies.map((dep) => dep.name) } : {}) },
        missingDependencies,
        satisfiedByBatch,
      };
    });
    const canInstallAll = items.every((item) => item.ok && !item.signature?.blocked) && plan.duplicates.length === 0 && plan.cycles.length === 0 && plan.missingDependencies.length === 0;
    return { items, order: plan.order, missingDependencies: plan.missingDependencies, duplicates: plan.duplicates, cycles: plan.cycles, canInstallAll };
  };

  const installFiles = async (params) => {
    if (!isObject(params)) throw marketError("bad-params", "installFiles expects { files, trusted?, allowMissingDependencies?, allowPartial?, enableManual? }");
    const state = readState(dataDir);
    const enableManual = params.enableManual === true;
    if (state.manualAllowed !== true && !enableManual) {
      throw marketError("manual-disabled", "Manual .fuyu package installation is turned off");
    }
    const allowMissing = params.allowMissingDependencies === true;
    const allowPartial = params.allowPartial === true;
    const batchTrusted = params.trusted === true;
    const { doc } = readVerifiedCachedIndex(dataDir, trust, nowFn());
    const parsed = parseEntries(params.files, state, doc);
    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const plan = planOfflinePackageBatch(parsed, installedById);

    const failed = [];
    for (const entry of parsed) {
      if (!entry.ok) {
        if (!allowPartial) throw marketError(entry.code, entry.message, { fileName: entry.fileName });
        failed.push({ index: entry.index, fileName: entry.fileName, code: entry.code, message: entry.message });
      } else if (entry.signature.blocked) {
        const message = `Official plugin ${entry.id || entry.fileName} failed signature verification and cannot be installed from a file`;
        if (!allowPartial) throw marketError("bad-official-signature", message, { fileName: entry.fileName, status: entry.signature.status, problems: entry.signature.problems });
        failed.push({ index: entry.index, fileName: entry.fileName, id: entry.id, code: "bad-official-signature", message });
      }
    }
    if (plan.duplicates.length > 0 && !allowPartial) {
      throw marketError("duplicate-plugin", `Duplicate plugin packages in batch: ${plan.duplicates.map((d) => d.id).join(", ")}`, { duplicates: plan.duplicates });
    }
    if (plan.cycles.length > 0 && !allowPartial) {
      throw marketError("circular-dependency", `Circular plugin dependencies in batch: ${plan.cycles[0].join(" -> ")}`, { cycles: plan.cycles });
    }
    if (plan.missingDependencies.length > 0 && !allowMissing && !allowPartial) {
      const detail = plan.missingDependencies.map((dep) => `${dep.plugin} requires ${dep.dependency}@${dep.range} (${dep.reason})`).join("; ");
      throw marketError("missing-dependency", `Missing required plugin dependencies: ${detail}`, { missingDependencies: plan.missingDependencies });
    }

    const entryById = new Map();
    for (const entry of parsed) {
      if (entry.ok && !entry.signature.blocked && !entryById.has(entry.id)) entryById.set(entry.id, entry);
    }
    const orderedIds = plan.order.filter((id) => {
      if (!allowMissing && (plan.missingByPlugin.get(id)?.length ?? 0) > 0) {
        const entry = entryById.get(id);
        failed.push({
          index: entry.index,
          fileName: entry.fileName,
          id,
          code: "missing-dependency",
          message: `Missing required dependencies for ${id}`,
        });
        return false;
      }
      return true;
    });

    const staged = [];
    const stagedEntries = [];
    try {
      for (const id of orderedIds) {
        const entry = entryById.get(id);
        const verified = entry.signature.status === "verified-market";
        const official = entry.signature.officialScope && verified;
        const trusted = (batchTrusted || entry.trusted) ? true : undefined;
        const stagedPkg = stagePackage(entry.buf, {
          dir: pluginsDir,
          source: "manual",
          allowManual: true,
          appVersion,
          official,
          verified,
          ...(trusted ? { trusted: true } : {}),
          expectedSha256: entry.expectedSha256,
          revocations: state.revocations,
        });
        staged.push(stagedPkg);
        stagedEntries.push({ entry, official });
      }
    } catch (error) {
      discardStaged(staged);
      throw error;
    }

    const committed = staged.length > 0 ? commitStaged(pluginsDir, staged) : [];
    const nextManualSignatures = { ...state.manualSignatures };
    const nextTrustedAuthors = { ...state.trustedAuthors };
    const installed = [];

    for (let i = 0; i < committed.length; i += 1) {
      const result = committed[i];
      const { entry, official } = stagedEntries[i];
      let network = [];
      try {
        const pkg = JSON.parse(readFileSync(join(result.root, "package.json"), "utf8"));
        if (Array.isArray(pkg?.fuyu?.network)) network = [...pkg.fuyu.network];
      } catch {
        network = [];
      }
      nextManualSignatures[result.id] = installedSignatureRecord(result.version, entry.signature);
      if (entry.signature.status === "verified-author" && entry.signature.keyId) {
        const pluginEntry = doc?.plugins?.find((item) => item?.name === result.id);
        const matchedKey = pluginEntry?.authorKeys?.find((key) => key?.keyId === entry.signature.keyId);
        const repository = repositoryOfManifest(entry.manifest) ?? state.trustedAuthors[result.id]?.repository;
        if (repository) {
          nextTrustedAuthors[result.id] = {
            keyId: entry.signature.keyId,
            ...(matchedKey?.publicKey ? { publicKey: matchedKey.publicKey } : {}),
            repository,
          };
        }
      }
      installed.push({
        id: result.id,
        version: result.version,
        source: "manual",
        sha256: result.sha256,
        signature: entry.signature,
        confirmation: { ...result.confirmation, unreviewed: entry.signature.status !== "verified-market", official, network },
        missingDependencies: plan.missingByPlugin.get(result.id) ?? [],
      });
    }

    writeState(dataDir, { ...state, ...(enableManual ? { manualAllowed: true } : {}), trustedAuthors: nextTrustedAuthors, manualSignatures: nextManualSignatures });
    if (installed.length > 0) await announceInstalled();
    return { installed, failed, missingDependencies: plan.missingDependencies };
  };

  return { inspectPackages, installFiles };
}
