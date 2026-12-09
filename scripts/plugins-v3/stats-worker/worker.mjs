import { createStatsHandler } from "./core.mjs";

const handleRequest = createStatsHandler();

export default {
  async fetch(request, env) {
    return handleRequest(request, env);
  },
};
