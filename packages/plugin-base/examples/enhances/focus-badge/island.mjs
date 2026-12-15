export const name = "example-focus-badge-island";
export const inject = ["slots", "host"];

export function apply(ctx) {
  ctx.slots.add("island.collapsed/v1", {
    id: "focus-badge-pill",
    component: async () => {
      const data = await ctx.host.call("state");
      if (data.enhanced && data.baseSummary) {
        return {
          mode: "enhanced",
          text: `${data.core} + ${data.baseSummary.label} #${data.baseSummary.sessions}`,
        };
      }
      return {
        mode: "base",
        text: data.core,
      };
    },
  });
}
