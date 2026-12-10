import { useEffect, useState, type ReactNode } from "react";
import { recordMilestone, startupBuffer } from "../../lib/startupTrace";
import { prepareTodoStore } from "./todoMigration";

export function TodosGate({ children }: { children: ReactNode }) {
  const [ready, setReady] = useState(false);

  useEffect(() => {
    let mounted = true;
    void prepareTodoStore().finally(() => {
      recordMilestone(startupBuffer(), "todos_ready");
      if (mounted) setReady(true);
    });
    return () => {
      mounted = false;
    };
  }, []);

  return ready ? children : null;
}
