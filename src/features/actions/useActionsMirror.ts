import { useEffect } from "react";
import { actionsV1 } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import type { ActionDoc } from "./mirror.ts";
import { createMirrorSync } from "./mirrorSync.ts";
import { loadMirror, loadMirrorLocal, saveMirror, saveMirrorLocal, subscribeMirror } from "./storage.ts";

const actions = windowServices.get(actionsV1);

export function useActionsMirror() {
  useEffect(() => {
    const sync = createMirrorSync({
      list: async () => {
        const answer = await actions.list();
        return {
          docs: answer.actions.map((entry) => entry.doc as ActionDoc),
          unknown: new Set(answer.broken.map((item) => item.id).filter((id): id is string => typeof id === "string")),
        };
      },
      save: (doc) => actions.save({ doc }),
      remove: (id) => actions.remove({ id }),
      loadMirror,
      saveMirror,
      loadLocal: loadMirrorLocal,
      saveLocal: saveMirrorLocal,
    });
    const run = () => void sync.run();
    run();
    const offWatch = windowServices.watch(run);
    const offChanged = actions.on("changed", run);
    const offStorage = subscribeMirror(run);
    return () => {
      offWatch();
      void offChanged();
      offStorage();
    };
  }, []);
}
