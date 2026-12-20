export interface OpenedPluginPackage {
  seq: number;
  fileName: string;
  base64: string;
}

export interface PendingPackageInput {
  fileName: string;
  base64: string;
}

export type PendingResult = { pkg: OpenedPluginPackage | null; error: string | null };

export function createPackageHandoffQueue(takePending: () => Promise<PendingPackageInput[]>) {
  const bufferedPackages: OpenedPluginPackage[] = [];
  let inFlightPackage: Promise<PendingResult> | null = null;
  let nextPackageSeq = 0;

  const offer = (fileName: string, base64: string): OpenedPluginPackage => {
    nextPackageSeq += 1;
    const entry = { seq: nextPackageSeq, fileName, base64 };
    bufferedPackages.push(entry);
    return entry;
  };

  const peek = (): OpenedPluginPackage | null => bufferedPackages[0] ?? null;

  const consume = (seq: number): OpenedPluginPackage | null => {
    const index = bufferedPackages.findIndex((item) => item.seq === seq);
    if (index !== -1) bufferedPackages.splice(index, 1);
    return peek();
  };

  const pull = (formatError: (error: unknown) => string): Promise<PendingResult> => {
    if (inFlightPackage) return inFlightPackage;
    inFlightPackage = takePending()
      .then((taken) => {
        if (Array.isArray(taken)) {
          for (const item of taken) {
            if (item && typeof item.fileName === "string" && typeof item.base64 === "string") {
              offer(item.fileName, item.base64);
            }
          }
        }
        return { pkg: peek(), error: null };
      })
      .catch((failure: unknown) => ({ pkg: peek(), error: formatError(failure) }))
      .finally(() => {
        inFlightPackage = null;
      });
    return inFlightPackage;
  };

  return { offer, peek, consume, pull };
}
