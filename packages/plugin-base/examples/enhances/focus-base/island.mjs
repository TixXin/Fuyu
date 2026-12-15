export const name = "example-focus-base-island";
export const inject = ["slots", "host"];

export function apply(ctx) {
  ctx.slots.add("island.collapsed/v1", {
    id: "focus-base-pill",
    component: async () => {
      const data = await ctx.host.call("summary");
      return { text: `${data.label} #${data.sessions}` };
    },
  });
}
