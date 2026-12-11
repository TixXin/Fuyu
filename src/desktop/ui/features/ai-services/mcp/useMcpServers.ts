import { useCallback, useEffect, useState } from "react";
import { deleteMcpServer, getMcpServers, importMcpServers, saveMcpServer, type McpImportResult, type McpServerInput, type McpServerView } from "./api.ts";

export function useMcpServers(onError: (error: unknown) => void) {
  const [servers, setServers] = useState<McpServerView[] | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let live = true;
    getMcpServers()
      .then((list) => live && setServers(list))
      .catch((error: unknown) => {
        if (!live) return;
        setServers([]);
        onError(error);
      });
    return () => {
      live = false;
    };
  }, [onError]);

  const run = useCallback(
    async <T,>(work: () => Promise<T>): Promise<T | null> => {
      setBusy(true);
      try {
        return await work();
      } catch (error) {
        onError(error);
        return null;
      } finally {
        setBusy(false);
      }
    },
    [onError],
  );

  const save = useCallback(
    (input: McpServerInput) =>
      run(async () => {
        const list = await saveMcpServer(input);
        setServers(list);
        return list;
      }),
    [run],
  );

  const remove = useCallback(
    (id: string) =>
      run(async () => {
        const list = await deleteMcpServer(id);
        setServers(list);
        return list;
      }),
    [run],
  );

  const importAll = useCallback(
    () =>
      run(async (): Promise<McpImportResult> => {
        const result = await importMcpServers();
        setServers(await getMcpServers());
        return result;
      }),
    [run],
  );

  return { servers, busy, save, remove, importAll };
}
