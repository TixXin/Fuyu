import { readFileSync } from "node:fs";
import { join } from "node:path";
import { inspectPackage as inspectFuyuPackage, installPackage } from "../../../../../../packages/plugin-cli/src/installer.mjs";
import { readPackage, sha256Hex, verifyPackage } from "../../../../../../packages/plugin-manifest/src/index.mjs";
import { isPublicKeyEntry } from "../../../../../../packages/plugin-market/src/index.mjs";
import { missingRequiredPlugins } from "./marketDependencies.mjs";
import { fileSignerChanged, forgetPluginGrants } from "./marketSignerChange.mjs";
import { checkCachedRevocationFreshness, checkPackageRevocation, effectiveOfflineRevocations, readVerifiedCachedRevocations } from "./marketRevocations.mjs";
import { applyMapDiff, decodeBase64, isKeyEndorsedBy, isObject, marketError, readInstalledPackages, readState, readVerifiedCachedIndex, readYmlEntries, updateState } from "./marketStore.mjs";

const OFFICIAL_SCOPE = "@fuyu/";

function collectMarketKeys(trust) {
  const candidates = Array.isArray(trust?.package) && trust.package.length > 0
    ? trust.package
    : Array.isArray(trust?.index)
      ? trust.index
      : [];
  return candidates.filter(isPublicKeyEntry);
}

function collectAuthorKeys(id, doc, trustedAuthors) {
  const seen = new Set();
  const keys = [];
  const add = (entry) => {
    if (!isPublicKeyEntry(entry) || seen.has(entry.keyId)) return;
    seen.add(entry.keyId);
    keys.push({ keyId: entry.keyId, publicKey: entry.publicKey });
  };
  const pluginEntry = doc?.plugins?.find((item) => item?.name === id) ?? null;
  for (const key of pluginEntry?.authorKeys ?? []) add(key);
  const pinned = trustedAuthors?.[id];
  if (pinned?.keyId && pinned?.publicKey) add({ keyId: pinned.keyId, publicKey: pinned.publicKey });
  return { keys, pluginEntry, pinned };
}

export function repositoryOfManifest(manifest) {
  const repo = manifest?.repository;
  if (typeof repo === "string" && repo.trim()) return repo.trim();
  if (repo && typeof repo === "object" && typeof repo.url === "string" && repo.url.trim()) return repo.url.trim();
  return null;
}

function matchOfficialIndexEntry(doc, id, version, sha256) {
  if (!doc || !Array.isArray(doc.plugins) || !id || !version || !sha256) return null;
  const pluginEntry = doc.plugins.find((item) => item?.name === id && item?.publisher?.official === true);
  if (!pluginEntry || !Array.isArray(pluginEntry.versions)) return null;
  const expected = sha256.toLowerCase();
  return pluginEntry.versions.find(
    (item) => item?.version === version && typeof item?.sha256 === "string" && item.sha256.toLowerCase() === expected,
  ) ?? null;
}

export function readOfflineVerificationContext(dataDir, trust, now, state) {
  const cachedIndex = readVerifiedCachedIndex(dataDir, trust, now, state.lastIndexSerial);
  const cachedRevocations = readVerifiedCachedRevocations(dataDir, trust, now, state.revocations?.serial);
  const revocations = effectiveOfflineRevocations(state.revocations, cachedRevocations);
  const revocationCheck = checkCachedRevocationFreshness({ doc: cachedIndex.doc, cachedRevocations, state });
  return {
    doc: cachedIndex.doc,
    indexKeyId: cachedIndex.keyId,
    indexError: cachedIndex.error,
    revocations,
    revocationCheck,
  };
}

export function verifyManualPackageSignature({ buf, trust, doc = null, indexKeyId = null, trustedAuthors = {}, revocationCheck = null }) {
  const parsed = readPackage(buf);
  const id = typeof parsed.manifest?.name === "string" ? parsed.manifest.name : "";
  const officialScope = id.toLowerCase().startsWith(OFFICIAL_SCOPE);
  const marketKeys = collectMarketKeys(trust);
  const { keys: authorKeys, pluginEntry, pinned } = collectAuthorKeys(id, doc, trustedAuthors);
  const verified = verifyPackage(buf, { market: marketKeys, author: authorKeys });

  if (verified.market) {
    return {
      id,
      manifest: verified.manifest,
      signature: {
        status: "verified-market",
        role: "market",
        keyId: verified.market,
        officialScope,
        blocked: false,
        problems: [],
      },
    };
  }

  if (officialScope) {
    if (!verified.signed && doc) {
      const matched = matchOfficialIndexEntry(doc, id, verified.manifest?.version, sha256Hex(buf));
      if (matched) {
        if (!revocationCheck || revocationCheck.ok) {
          return {
            id,
            manifest: verified.manifest,
            signature: {
              status: "verified-market",
              role: "market",
              keyId: indexKeyId ?? marketKeys[0]?.keyId ?? null,
              officialScope: true,
              blocked: false,
              problems: [],
            },
          };
        }
        return {
          id,
          manifest: verified.manifest,
          signature: {
            status: "missing",
            role: null,
            keyId: null,
            officialScope: true,
            blocked: true,
            reason: revocationCheck.reason,
            problems: [revocationCheck.problem],
          },
        };
      }
    }
    const reason = verified.signed ? "mismatch" : doc ? "not-in-index" : "no-market-index";
    const defaultProblem = reason === "no-market-index"
      ? "official package signature cannot be verified without a cached market index"
      : "official package signature is missing and does not match the verified market index";
    return {
      id,
      manifest: verified.manifest,
      signature: {
        status: verified.signed ? "mismatch" : "missing",
        role: null,
        keyId: null,
        officialScope: true,
        blocked: true,
        reason,
        problems: verified.problems.length > 0 ? verified.problems : [defaultProblem],
      },
    };
  }

  if (verified.author) {
    const pinnedKey = pinned?.keyId ?? null;
    const keyMatchesPin = !pinnedKey || verified.author === pinnedKey || isKeyEndorsedBy(id, verified.author, pluginEntry?.authorKeys ?? [], pinnedKey);
    if (keyMatchesPin) {
      return {
        id,
        manifest: verified.manifest,
        signature: {
          status: "verified-author",
          role: "author",
          keyId: verified.author,
          officialScope: false,
          blocked: false,
          problems: [],
        },
      };
    }
    return {
      id,
      manifest: verified.manifest,
      signature: {
        status: "mismatch",
        role: null,
        keyId: null,
        officialScope: false,
        blocked: false,
        problems: [`author key ${verified.author} does not match pinned key ${pinnedKey}`],
      },
    };
  }

  if (!verified.signed) {
    return {
      id,
      manifest: verified.manifest,
      signature: {
        status: "missing",
        role: null,
        keyId: null,
        officialScope: false,
        blocked: false,
        problems: [],
      },
    };
  }

  return {
    id,
    manifest: verified.manifest,
    signature: {
      status: "mismatch",
      role: null,
      keyId: null,
      officialScope: false,
      blocked: false,
      problems: verified.problems,
    },
  };
}

export function installedSignatureRecord(version, signature, sha256 = null) {
  const bytes = typeof sha256 === "string" && sha256 ? { sha256: sha256.toLowerCase() } : {};
  if (signature?.status === "verified-market") {
    return { version, status: "verified-market", role: "market", keyId: signature.keyId ?? null, reason: null, ...bytes };
  }
  if (signature?.status === "verified-author") {
    return { version, status: "verified-author", role: "author", keyId: signature.keyId ?? null, reason: null, ...bytes };
  }
  return {
    version,
    status: "unverified",
    role: null,
    keyId: null,
    reason: signature?.status === "mismatch" ? "mismatch" : "missing",
    ...bytes,
  };
}

export function installedSignatureView(manualSignatures, id, version, source) {
  if (source !== "manual") return null;
  const saved = manualSignatures?.[id];
  if (saved && saved.version === version) {
    return {
      status: saved.status,
      role: saved.role ?? null,
      keyId: saved.keyId ?? null,
      reason: saved.reason ?? null,
    };
  }
  return { status: "unverified", role: null, keyId: null, reason: "missing" };
}

export function createManualPackageHandler({ dataDir, pluginsDir, appVersion, trust, nowFn, announceInstalled, forgets = null }) {
  const inspectPackage = async (params) => {
    if (!isObject(params)) throw marketError("bad-params", "inspectPackage expects { base64 }");
    const buf = decodeBase64(params.base64);
    const state = readState(dataDir);
    const { doc, indexKeyId, revocations, revocationCheck } = readOfflineVerificationContext(dataDir, trust, nowFn(), state);
    const { signature } = verifyManualPackageSignature({ buf, trust, doc, indexKeyId, trustedAuthors: state.trustedAuthors, revocationCheck });
    const inspected = inspectFuyuPackage(buf, { source: "manual", allowManual: true, appVersion, official: signature.officialScope });
    const rev = checkPackageRevocation(revocations, inspected.id, inspected.version);
    const fuyu = isObject(inspected.manifest?.fuyu) ? inspected.manifest.fuyu : {};
    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const changed = fileSignerChanged({ installed: installedById.get(inspected.id), manualSignatures: state.manualSignatures, trustedAuthors: state.trustedAuthors, signature, sha256: inspected.sha256, id: inspected.id, doc });
    const alreadyTrusted = !changed && signature.status !== "verified-market" && readYmlEntries(join(pluginsDir, "plugins.yml")).get(inspected.id)?.trusted === true;
    const missingRequired = missingRequiredPlugins(fuyu.requires, installedById);
    return {
      id: inspected.id,
      version: inspected.version,
      sha256: inspected.sha256,
      signature,
      revocation: rev ? { level: rev.level, reasons: rev.reasons } : null,
      confirmation: {
        ...inspected.confirmation,
        unreviewed: signature.status !== "verified-market",
        official: signature.officialScope && signature.status === "verified-market",
        network: Array.isArray(fuyu.network) ? [...fuyu.network] : [],
        ...(alreadyTrusted ? { alreadyTrusted: true } : {}),
        ...(changed ? { signerChanged: true } : {}),
        ...(missingRequired.length > 0 ? { requiredPlugins: missingRequired } : {}),
      },
    };
  };

  const installFile = async (params) => {
    if (!isObject(params)) throw marketError("bad-params", "installFile expects { base64, expectedSha256? }");
    const state = readState(dataDir);
    if (state.manualAllowed !== true) throw marketError("manual-disabled", "Manual .fuyu package installation is turned off");
    const buf = decodeBase64(params.base64);
    const { doc, indexKeyId, revocations, revocationCheck } = readOfflineVerificationContext(dataDir, trust, nowFn(), state);
    const { id, manifest, signature } = verifyManualPackageSignature({ buf, trust, doc, indexKeyId, trustedAuthors: state.trustedAuthors, revocationCheck });
    const rev = checkPackageRevocation(revocations, id, manifest?.version);
    if (rev?.blocked) {
      throw marketError("revoked", `${id}@${manifest?.version ?? ""} has been revoked and cannot be installed`, { reasons: rev.reasons });
    }
    if (signature.blocked) {
      throw marketError(
        "bad-official-signature",
        `Official plugin ${id || "package"} failed signature verification and cannot be installed from a file`,
        { status: signature.status, reason: signature.reason ?? null, problems: signature.problems },
      );
    }
    const verified = signature.status === "verified-market";
    const official = signature.officialScope && verified;
    const previous = readInstalledPackages(pluginsDir).find((item) => item.id === id);
    const changed = fileSignerChanged({ installed: previous, manualSignatures: state.manualSignatures, trustedAuthors: state.trustedAuthors, signature, sha256: sha256Hex(buf), id, doc });
    if (changed) await forgetPluginGrants(forgets, id, { strict: true });
    const installed = installPackage(buf, {
      dir: pluginsDir,
      source: "manual",
      allowManual: true,
      appVersion,
      official,
      verified,
      ...(changed ? { trusted: false } : {}),
      expectedSha256: typeof params.expectedSha256 === "string" ? params.expectedSha256 : undefined,
      revocations,
    });
    let network = [];
    try {
      const pkg = JSON.parse(readFileSync(join(installed.root, "package.json"), "utf8"));
      if (Array.isArray(pkg?.fuyu?.network)) network = [...pkg.fuyu.network];
    } catch {
      network = [];
    }
    const nextManualSignatures = { ...state.manualSignatures, [installed.id]: installedSignatureRecord(installed.version, signature, installed.sha256) };
    const nextTrustedAuthors = { ...state.trustedAuthors };
    if (signature.status === "verified-author" && signature.keyId) {
      const pluginEntry = doc?.plugins?.find((item) => item?.name === installed.id);
      const matchedKey = pluginEntry?.authorKeys?.find((key) => key?.keyId === signature.keyId);
      const repository = repositoryOfManifest(manifest) ?? state.trustedAuthors[installed.id]?.repository;
      if (repository) {
        nextTrustedAuthors[installed.id] = {
          keyId: signature.keyId,
          ...(matchedKey?.publicKey ? { publicKey: matchedKey.publicKey } : {}),
          repository,
        };
      }
    }
    updateState(dataDir, state, (cur) => ({
      trustedAuthors: applyMapDiff(cur.trustedAuthors, state.trustedAuthors, nextTrustedAuthors),
      manualSignatures: applyMapDiff(cur.manualSignatures, state.manualSignatures, nextManualSignatures),
    }));
    await announceInstalled();
    return {
      id: installed.id,
      version: installed.version,
      source: "manual",
      sha256: installed.sha256,
      signature,
      confirmation: { ...installed.confirmation, unreviewed: signature.status !== "verified-market", official, network, ...(changed ? { signerChanged: true } : {}) },
    };
  };

  return { inspectPackage, installFile };
}
