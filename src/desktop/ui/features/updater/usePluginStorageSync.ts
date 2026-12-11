import { useEffect } from "react";
import { pluginStorageV1 } from "@fuyu/plugin-services";
import { loadStorageLocal, loadStorageMirror, saveStorageLocal, saveStorageMirror, subscribeStorageMirror } from "../../lib/plugin-storage/storage";
import { windowServices } from "../plugin-kernel/services";
import { createStorageSync } from "./pluginStorageSync";

const storage = windowServices.get(pluginStorageV1);

export function usePluginStorageSync() {
  useEffect(() => {
    const sync = createStorageSync({
      list: async () => (await storage.list()).items,
      replace: (item) => storage.replace(item as { id: string; values: Parameters<typeof storage.replace>[0]["values"] }),
      loadMirror: loadStorageMirror,
      saveMirror: saveStorageMirror,
      loadLocal: loadStorageLocal,
      saveLocal: saveStorageLocal,
    });
    const run = () => void sync.run();
    run();
    const offWatch = windowServices.watch(run);
    const offChanged = storage.on("changed", run);
    const offMirror = subscribeStorageMirror(run);
    return () => {
      offWatch();
      void offChanged();
      offMirror();
    };
  }, []);
}
