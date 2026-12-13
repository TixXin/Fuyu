export type Attend = (params: { attending: boolean }) => Promise<unknown>;

export function createAttendance(attend: Attend, connected: () => number) {
  let told = false;

  const tell = async (attending: boolean) => {
    told = attending;
    try {
      await attend({ attending });
    } catch {
      if (told === attending) told = !attending;
    }
  };

  return {
    sync() {
      const attending = connected() > 0;
      return attending === told ? Promise.resolve() : tell(attending);
    },
    async repeat() {
      if (told) await attend({ attending: true }).catch(() => undefined);
    },
    async stop() {
      if (told) await tell(false);
    },
  };
}
