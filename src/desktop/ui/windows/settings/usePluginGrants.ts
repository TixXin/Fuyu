import { useEffect, useMemo, useState } from "react";
import {
  getPluginApprovalGrants,
  listenPluginApprovalGrantsChanged,
  setPluginApprovalGrant,
  type PluginApprovalGrant,
} from "../../features/agent-status/approvals/api";
import {
  getPluginPointerGrants,
  getPluginSystemGrants,
  listenPluginPointerGrantsChanged,
  listenPluginSystemGrantsChanged,
  type PluginPointerGrant,
  type PluginSystemGrant,
} from "../../features/plugin-kernel/api";
import {
  getPluginSelectionGrants,
  listenPluginSelectionGrantsChanged,
  type PluginSelectionGrant,
} from "../../features/plugin-kernel/selection/api";
import { NO_GRANTS, type PluginGrants } from "./pluginGrantNeeds";

interface GrantLists {
  system: PluginSystemGrant[] | null;
  pointer: PluginPointerGrant[] | null;
  selection: PluginSelectionGrant[] | null;
  approvals: PluginApprovalGrant[] | null;
}

type Kind = keyof GrantLists;

const EMPTY: GrantLists = { system: null, pointer: null, selection: null, approvals: null };

function watch<K extends Kind>(
  kind: K,
  load: () => Promise<NonNullable<GrantLists[K]>>,
  listen: (handler: (items: NonNullable<GrantLists[K]>) => void) => Promise<() => void>,
  set: (kind: K, items: NonNullable<GrantLists[K]>) => void,
  alive: () => boolean,
): () => void {
  let stop: (() => void) | undefined;
  const take = (items: unknown) => {
    if (alive()) set(kind, (Array.isArray(items) ? items : []) as NonNullable<GrantLists[K]>);
  };
  void load().then(take).catch(() => take([]));
  void listen(take)
    .then((unlisten) => (alive() ? (stop = unlisten) : unlisten()))
    .catch(() => undefined);
  return () => stop?.();
}

export const grantApprovalLevel = setPluginApprovalGrant;

export function pluginGrantsOf(lists: GrantLists, pluginId: string, approvalsUnknown = false): PluginGrants {
  return {
    ...(approvalsUnknown ? { approvalsUnknown } : {}),
    system: lists.system?.find((item) => item.pluginId === pluginId)?.scopes ?? NO_GRANTS.system,
    pointer: lists.pointer?.find((item) => item.pluginId === pluginId)?.scopes ?? NO_GRANTS.pointer,
    selection: Boolean(lists.selection?.some((item) => item.pluginId === pluginId)),
    approvals: Boolean(lists.approvals?.some((item) => item.pluginId === pluginId)),
  };
}

export function usePluginGrants(active: boolean): ((pluginId: string) => PluginGrants) | null {
  const [lists, setLists] = useState<GrantLists>(EMPTY);
  const [approvalsUnknown, setApprovalsUnknown] = useState(false);

  useEffect(() => {
    if (!active) return undefined;
    let live = true;
    const alive = () => live;
    const set = <K extends Kind>(kind: K, items: NonNullable<GrantLists[K]>) => setLists((current) => ({ ...current, [kind]: items }));
    const stops = [
      watch("system", getPluginSystemGrants, listenPluginSystemGrantsChanged, set, alive),
      watch("pointer", getPluginPointerGrants, listenPluginPointerGrantsChanged, set, alive),
      watch("selection", getPluginSelectionGrants, listenPluginSelectionGrantsChanged, set, alive),
      watch(
        "approvals",
        () => getPluginApprovalGrants().then((items) => (alive() && setApprovalsUnknown(false), items), (failure: unknown) => (alive() && setApprovalsUnknown(true), Promise.reject(failure))),
        (handler) => listenPluginApprovalGrantsChanged((items) => (alive() && Array.isArray(items) && setApprovalsUnknown(false), handler(items))),
        set,
        alive,
      ),
    ];
    return () => {
      live = false;
      stops.forEach((stop) => stop());
    };
  }, [active]);

  const ready = lists.system !== null && lists.pointer !== null && lists.selection !== null && lists.approvals !== null;
  return useMemo(() => (active && ready ? (pluginId: string) => pluginGrantsOf(lists, pluginId, approvalsUnknown) : null), [active, ready, lists, approvalsUnknown]);
}
