import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getAudioOutputs, listenAudioOutputsChanged, setDefaultAudioOutput } from "./api";
import { defaultAudioOutput, markDefaultAudioOutput, type AudioOutputDevice } from "./model.ts";

export type AudioOutputsState = {
  devices: AudioOutputDevice[];
  current: AudioOutputDevice | null;
  loading: boolean;
  switchingId: string | null;
  error: unknown;
  refresh: () => Promise<void>;
  select: (id: string) => Promise<boolean>;
};

export function useAudioOutputs(): AudioOutputsState {
  const [devices, setDevices] = useState<AudioOutputDevice[]>([]);
  const [loading, setLoading] = useState(true);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [error, setError] = useState<unknown>(null);
  const aliveRef = useRef(true);
  const requestIdRef = useRef(0);

  const refresh = useCallback(async () => {
    const requestId = requestIdRef.current + 1;
    requestIdRef.current = requestId;
    try {
      const next = await getAudioOutputs();
      if (!aliveRef.current || requestId !== requestIdRef.current) return;
      setDevices(next);
      setError(null);
    } catch (failure: unknown) {
      if (!aliveRef.current || requestId !== requestIdRef.current) return;
      console.error("Failed to list audio outputs", failure);
    } finally {
      if (aliveRef.current && requestId === requestIdRef.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    aliveRef.current = true;
    let stop: (() => void) | null = null;
    void refresh();
    void listenAudioOutputsChanged((next) => {
      if (aliveRef.current) {
        setDevices(next);
        setLoading(false);
      }
    })
      .then((unlisten) => {
        if (aliveRef.current) stop = unlisten;
        else unlisten();
      })
      .catch((failure: unknown) => console.error("Failed to listen for audio output changes", failure));
    return () => {
      aliveRef.current = false;
      stop?.();
    };
  }, [refresh]);

  const select = useCallback(async (id: string) => {
    setError(null);
    setSwitchingId(id);
    try {
      const next = await setDefaultAudioOutput(id);
      if (!aliveRef.current) return false;
      setDevices((current) => (next.length > 0 ? next : markDefaultAudioOutput(current, id)));
      return true;
    } catch (failure: unknown) {
      if (aliveRef.current) setError(failure);
      return false;
    } finally {
      if (aliveRef.current) setSwitchingId(null);
    }
  }, []);

  const current = useMemo(() => defaultAudioOutput(devices), [devices]);

  return { devices, current, loading, switchingId, error, refresh, select };
}
