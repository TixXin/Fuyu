import { calendarV1 } from "@fuyu/plugin-services";
import { buildHolidayMarkMap } from "../../../utils/workday.ts";

export function attachHolidaySync(ctx) {
  let lastSignature = null;

  ctx.inject([calendarV1.name], (inner) => {
    const calendar = inner.services.get(calendarV1);
    let disposed = false;

    const sync = async () => {
      if (disposed) return;
      try {
        const result = await calendar.events({ refresh: false });
        if (disposed || !result || !Array.isArray(result.events)) return;
        const marks = Object.fromEntries(buildHolidayMarkMap(result.events).entries());
        const signature = JSON.stringify(marks);
        if (signature === lastSignature) return;
        lastSignature = signature;
        await inner.rust.call("todos.setHolidayMarks", { marks }).catch(() => undefined);
      } catch {
        return;
      }
    };

    void sync();
    const stopChanged = calendar.on("changed", () => void sync());
    inner.on("dispose", () => {
      disposed = true;
      if (typeof stopChanged === "function") void Promise.resolve(stopChanged()).catch(() => undefined);
    });
  });
}
