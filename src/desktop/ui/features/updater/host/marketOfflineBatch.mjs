import { readFileSync } from "node:fs";
import { join } from "node:path";
import { commitStaged, discardStaged, inspectPackage as inspectFuyuPackage, stagePackage } from "../../../../../../packages/plugin-cli/src/installer.mjs";
import { excludeBrokenBatchEntries, planOfflinePackageBatch } from "./marketDependencies.mjs";
import { installedSignatureRecord, readOfflineVerificationContext, repositoryOfManifest, verifyManualPackageSignature } from "./marketPackageSignature.mjs";
import { checkPackageRevocation } from "./marketRevocations.mjs";
import { fileSignerChanged, forgetPluginGrants } from "./marketSignerChange.mjs";
import { applyMapDiff, decodeBase64, isObject, marketError, readInstalledPackages, readState, readYmlEntries, updateState } from "./marketStore.mjs";

export const MAX_OFFLINE_BATCH_FILES = 32;
export const MAX_OFFLINE_PACKAGE_BYTES = 20 * 1024 * 1024;
export const MAX_OFFLINE_BATCH_TOTAL_BYTES = 100 * 1024 * 1024;

function decodeBoundedPackageBase64(base64) {
  if (typeof base64 !== "string" || !base64.trim()) throw marketError("bad-params", "base64 package bytes are required");
  const body = base64.includes(",") ? base64.slice(base64.indexOf(",") + 1).trim() : base64.trim();
  const maxEncodedChars = Math.ceil(MAX_OFFLINE_PACKAGE_BYTES / 3) * 4;
  if (body.length > maxEncodedChars * 2) {
    throw marketError("package-too-large", `Plugin package exceeds the ${MAX_OFFLINE_PACKAGE_BYTES} byte size limit`);
  }
  const compact = /\s/.test(body) ? body.replace(/\s+/g, "") : body;
  const padding = compact.endsWith("==") ? 2 : compact.endsWith("=") ? 1 : 0;
  const estimated = Math.floor((compact.length * 3) / 4) - padding;
  if (estimated > MAX_OFFLINE_PACKAGE_BYTES) {
    throw marketError("package-too-large", `Plugin package exceeds the ${MAX_OFFLINE_PACKAGE_BYTES} byte size limit`);
  }
  const buf = decodeBase64(compact);
  if (buf.length > MAX_OFFLINE_PACKAGE_BYTES) {
    throw marketError("package-too-large", `Plugin package exceeds the ${MAX_OFFLINE_PACKAGE_BYTES} byte size limit`);
  }
  return buf;
}

function selectBatchOutcomes(parsed, plan, { allowMissing = false } = {}) {
  const failed = [];
  const skippedByIndex = new Map();
  const entryById = new Map();
  const recordSkip = (entry, info) => {
    const record = {
      index: entry.index,
      fileName: entry.fileName,
      ...(entry.id ? { id: entry.id } : {}),
      code: info.code,
      message: info.message,
      ...(info.reason ? { reason: info.reason } : {}),
      ...(Array.isArray(info.dependencies) && info.dependencies.length > 0 ? { dependencies: [...info.dependencies] } : {}),
      ...(Array.isArray(info.reasons) && info.reasons.length > 0 ? { reasons: [...info.reasons] } : {}),
    };
    failed.push(record);
    skippedByIndex.set(entry.index, {
      code: record.code,
      message: record.message,
      ...(record.reason ? { reason: record.reason } : {}),
      ...(record.dependencies ? { dependencies: record.dependencies } : {}),
      ...(record.reasons ? { reasons: record.reasons } : {}),
    });
  };

  for (const entry of parsed) {
    if (!entry.ok) {
      recordSkip(entry, { code: entry.code, message: entry.message });
    } else if (entry.revocation?.level === "disable") {
      recordSkip(entry, {
        code: "revoked",
        message: `${entry.id}@${entry.version} has been revoked and cannot be installed`,
        reasons: entry.revocation.reasons,
      });
    } else if (entry.signature.blocked) {
      recordSkip(entry, {
        code: "bad-official-signature",
        reason: entry.signature.reason ?? undefined,
        message: `Official plugin ${entry.id || entry.fileName} failed signature verification and cannot be installed from a file`,
      });
    } else if (entryById.has(entry.id)) {
      recordSkip(entry, {
        code: "duplicate-plugin",
        message: `Duplicate plugin package ${entry.id} in batch`,
      });
    } else {
      entryById.set(entry.id, entry);
    }
  }

  const orderSet = new Set(plan.order);
  for (const [id, entry] of entryById.entries()) {
    if (!orderSet.has(id)) {
      recordSkip(entry, {
        code: "circular-dependency",
        message: `Circular plugin dependency prevents installing ${id}`,
      });
    }
  }

  let orderedIds = plan.order;
  if (!allowMissing) {
    const resolved = excludeBrokenBatchEntries(plan.order, plan.missingByPlugin, plan.batchDepsByPlugin);
    orderedIds = resolved.keptIds;
    for (const [id, reason] of resolved.excluded.entries()) {
      const entry = entryById.get(id);
      if (entry) recordSkip(entry, reason);
    }
  }

  return { orderedIds, entryById, failed, skippedByIndex };
}

export function createOfflineBatchInstaller({ dataDir, pluginsDir, appVersion, trust, nowFn, announceInstalled, forgets = null }) {
  const parseEntries = (files, state, context) => {
    const { doc, indexKeyId, revocations, revocationCheck } = context;
    if (!Array.isArray(files) || files.length === 0) throw marketError("bad-params", "files must be a non-empty array");
    if (files.length > MAX_OFFLINE_BATCH_FILES) throw marketError("too-many-files", `Cannot process more than ${MAX_OFFLINE_BATCH_FILES} .fuyu packages at once`);
    const ymlEntries = readYmlEntries(join(pluginsDir, "plugins.yml"));
    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    let totalBytes = 0;
    const entries = [];
    for (let index = 0; index < files.length; index += 1) {
      const file = files[index];
      const fileName = typeof file?.fileName === "string" && file.fileName.trim() ? file.fileName.trim() : `package-${index + 1}.fuyu`;
      let buf;
      try {
        if (!isObject(file) || typeof file.base64 !== "string") throw marketError("bad-params", `Package #${index + 1} is missing base64 data`);
        buf = decodeBoundedPackageBase64(file.base64);
      } catch (error) {
        entries.push({
          index,
          fileName,
          ok: false,
          code: typeof error?.code === "string" ? error.code : "invalid-package",
          message: String(error?.message ?? error),
        });
        continue;
      }
      totalBytes += buf.length;
      if (totalBytes > MAX_OFFLINE_BATCH_TOTAL_BYTES) {
        throw marketError("batch-too-large", `Selected .fuyu packages exceed the ${MAX_OFFLINE_BATCH_TOTAL_BYTES} byte batch size limit`);
      }
      try {
        const { manifest, signature } = verifyManualPackageSignature({ buf, trust, doc, indexKeyId, trustedAuthors: state.trustedAuthors, revocationCheck });
        const inspected = inspectFuyuPackage(buf, { source: "manual", allowManual: true, appVersion, official: signature.officialScope });
        const rev = checkPackageRevocation(revocations, inspected.id, inspected.version);
        const fuyu = isObject(inspected.manifest?.fuyu) ? inspected.manifest.fuyu : {};
        const signerChanged = fileSignerChanged({ installed: installedById.get(inspected.id), manualSignatures: state.manualSignatures, trustedAuthors: state.trustedAuthors, signature, sha256: inspected.sha256, id: inspected.id, doc });
        const alreadyTrusted = !signerChanged && signature.status !== "verified-market" && ymlEntries.get(inspected.id)?.trusted === true;
        entries.push({
          index,
          fileName,
          ok: true,
          buf,
          manifest,
          expectedSha256: typeof file.expectedSha256 === "string" ? file.expectedSha256 : undefined,
          signerChanged,
          id: inspected.id,
          version: inspected.version,
          sha256: inspected.sha256,
          requires: isObject(fuyu.requires) ? fuyu.requires : {},
          signature,
          revocation: rev ? { level: rev.level, reasons: rev.reasons } : null,
          confirmation: {
            ...inspected.confirmation,
            unreviewed: signature.status !== "verified-market",
            official: signature.officialScope && signature.status === "verified-market",
            network: Array.isArray(fuyu.network) ? [...fuyu.network] : [],
            ...(alreadyTrusted ? { alreadyTrusted: true } : {}),
            ...(signerChanged ? { signerChanged: true } : {}),
          },
        });
      } catch (error) {
        entries.push({
          index,
          fileName,
          ok: false,
          code: typeof error?.code === "string" ? error.code : "invalid-package",
          message: String(error?.message ?? error),
        });
      }
    }
    return entries;
  };

  const inspectPackages = async (params) => {
    if (!isObject(params)) throw marketError("bad-params", "inspectPackages expects { files }");
    const state = readState(dataDir);
    const context = readOfflineVerificationContext(dataDir, trust, nowFn(), state);
    const parsed = parseEntries(params.files, state, context);
    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const plan = planOfflinePackageBatch(parsed, installedById);
    const outcome = selectBatchOutcomes(parsed, plan, { allowMissing: false });

    const items = parsed.map((entry) => {
      if (!entry.ok) return { index: entry.index, fileName: entry.fileName, ok: false, code: entry.code, message: entry.message };
      const missingDependencies = plan.missingByPlugin.get(entry.id) ?? [];
      const satisfiedByBatch = plan.batchDepsByPlugin.get(entry.id) ?? [];
      const skipReason = outcome.skippedByIndex.get(entry.index) ?? null;
      return {
        index: entry.index,
        fileName: entry.fileName,
        ok: true,
        id: entry.id,
        version: entry.version,
        sha256: entry.sha256,
        signature: entry.signature,
        revocation: entry.revocation,
        confirmation: { ...entry.confirmation, ...(missingDependencies.length > 0 ? { requiredPlugins: missingDependencies.map((dep) => dep.name) } : {}) },
        missingDependencies,
        satisfiedByBatch,
        willInstall: skipReason === null,
        skipReason,
      };
    });
    const canInstallAll = items.every((item) => item.ok && !item.signature?.blocked && item.revocation?.level !== "disable") && plan.duplicates.length === 0 && plan.cycles.length === 0 && plan.missingDependencies.length === 0;
    return {
      items,
      order: plan.order,
      installableIds: outcome.orderedIds,
      missingDependencies: plan.missingDependencies,
      duplicates: plan.duplicates,
      cycles: plan.cycles,
      canInstallAll,
    };
  };

  const installFiles = async (params) => {
    if (!isObject(params)) throw marketError("bad-params", "installFiles expects { files, allowMissingDependencies?, allowPartial? }");
    const state = readState(dataDir);
    if (state.manualAllowed !== true) {
      throw marketError("manual-disabled", "Manual .fuyu package installation is turned off");
    }
    const allowMissing = params.allowMissingDependencies === true;
    const allowPartial = params.allowPartial === true;
    const context = readOfflineVerificationContext(dataDir, trust, nowFn(), state);
    const { doc, revocations } = context;
    const parsed = parseEntries(params.files, state, context);
    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const plan = planOfflinePackageBatch(parsed, installedById);

    if (!allowPartial) {
      for (const entry of parsed) {
        if (!entry.ok) throw marketError(entry.code, entry.message, { fileName: entry.fileName });
        if (entry.revocation?.level === "disable") {
          throw marketError("revoked", `${entry.id}@${entry.version} has been revoked and cannot be installed`, {
            fileName: entry.fileName,
            id: entry.id,
            version: entry.version,
            reasons: entry.revocation.reasons,
          });
        }
        if (entry.signature.blocked) {
          const message = `Official plugin ${entry.id || entry.fileName} failed signature verification and cannot be installed from a file`;
          throw marketError("bad-official-signature", message, {
            fileName: entry.fileName,
            status: entry.signature.status,
            reason: entry.signature.reason ?? null,
            problems: entry.signature.problems,
          });
        }
      }
      if (plan.duplicates.length > 0) {
        throw marketError("duplicate-plugin", `Duplicate plugin packages in batch: ${plan.duplicates.map((d) => d.id).join(", ")}`, { duplicates: plan.duplicates });
      }
      if (plan.cycles.length > 0) {
        throw marketError("circular-dependency", `Circular plugin dependencies in batch: ${plan.cycles[0].join(" -> ")}`, { cycles: plan.cycles });
      }
      if (plan.missingDependencies.length > 0 && !allowMissing) {
        const detail = plan.missingDependencies.map((dep) => `${dep.plugin} requires ${dep.dependency}@${dep.range} (${dep.reason})`).join("; ");
        throw marketError("missing-dependency", `Missing required plugin dependencies: ${detail}`, { missingDependencies: plan.missingDependencies });
      }
    }

    const { orderedIds, entryById, failed } = selectBatchOutcomes(parsed, plan, { allowMissing });

    for (const id of orderedIds.filter((item) => entryById.get(item)?.signerChanged)) await forgetPluginGrants(forgets, id, { strict: true });
    const staged = [];
    const stagedEntries = [];
    try {
      for (const id of orderedIds) {
        const entry = entryById.get(id);
        const verified = entry.signature.status === "verified-market";
        const official = entry.signature.officialScope && verified;
        const stagedPkg = stagePackage(entry.buf, {
          dir: pluginsDir,
          source: "manual",
          allowManual: true,
          appVersion,
          official,
          verified,
          ...(entry.signerChanged ? { trusted: false } : {}),
          expectedSha256: entry.expectedSha256,
          revocations,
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
      nextManualSignatures[result.id] = installedSignatureRecord(result.version, entry.signature, result.sha256);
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

    if (installed.length > 0) {
      updateState(dataDir, state, (cur) => ({
        trustedAuthors: applyMapDiff(cur.trustedAuthors, state.trustedAuthors, nextTrustedAuthors),
        manualSignatures: applyMapDiff(cur.manualSignatures, state.manualSignatures, nextManualSignatures),
      }));
      await announceInstalled();
    }
    return { installed, failed, missingDependencies: plan.missingDependencies };
  };

  return { inspectPackages, installFiles };
}
