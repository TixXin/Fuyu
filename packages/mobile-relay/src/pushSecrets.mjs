import { readFileSync } from 'node:fs';
import { loadApnsKey } from './apns.mjs';
import { loadServiceAccount } from './fcm.mjs';

function value(env, name) {
  const raw = env[name];
  return typeof raw === 'string' && raw.trim() !== '' ? raw.trim() : '';
}

function secretText(env, inlineName, pathName, unescape = false, optional = false) {
  const inline = value(env, inlineName);
  if (inline) {
    return unescape && !inline.includes('\n') ? inline.replace(/\\n/g, '\n') : inline;
  }
  const path = value(env, pathName);
  if (!path) {
    return '';
  }
  try {
    return readFileSync(path, 'utf8');
  } catch (error) {
    if (optional && error?.code === 'ENOENT') {
      return '';
    }
    throw new Error(`${pathName} could not be read`);
  }
}

export function loadPushSecrets(env = process.env) {
  const grantSecret = secretText(env, 'FUYU_PUSH_GRANT_SECRET', 'FUYU_PUSH_GRANT_SECRET_PATH').trim();
  if (!grantSecret) {
    throw new Error('FUYU_PUSH_ENABLED is on but FUYU_PUSH_GRANT_SECRET is not set');
  }
  const previousGrantSecrets = [
    ...new Set(
      secretText(env, 'FUYU_PUSH_GRANT_SECRET_PREVIOUS', 'FUYU_PUSH_GRANT_SECRET_PREVIOUS_PATH', false, true)
        .split(/[\s,]+/)
        .filter((item) => item && item !== grantSecret),
    ),
  ].slice(0, 2);

  let apns = null;
  const apnsPem = secretText(env, 'FUYU_APNS_KEY', 'FUYU_APNS_KEY_PATH', true);
  const keyId = value(env, 'FUYU_APNS_KEY_ID');
  const teamId = value(env, 'FUYU_APNS_TEAM_ID');
  const topic = value(env, 'FUYU_APNS_TOPIC');
  if (apnsPem || keyId || teamId || topic) {
    if (!apnsPem || !keyId || !teamId || !topic) {
      throw new Error('APNs needs FUYU_APNS_KEY or FUYU_APNS_KEY_PATH, FUYU_APNS_KEY_ID, FUYU_APNS_TEAM_ID and FUYU_APNS_TOPIC together');
    }
    apns = { key: loadApnsKey(apnsPem), keyId, teamId, topic };
  }

  let fcm = null;
  const accountText = secretText(env, 'FUYU_FCM_SERVICE_ACCOUNT', 'FUYU_FCM_SERVICE_ACCOUNT_PATH');
  if (accountText) {
    const account = loadServiceAccount(accountText);
    const projectId = value(env, 'FUYU_FCM_PROJECT_ID') || account.projectId;
    if (!projectId) {
      throw new Error('FCM needs FUYU_FCM_PROJECT_ID or a project_id in the service account');
    }
    fcm = { account, projectId };
  }

  return { grantSecret, previousGrantSecrets, apns, fcm };
}
