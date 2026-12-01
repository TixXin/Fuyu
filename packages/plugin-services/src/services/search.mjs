import { defineService } from "../define.mjs";

export const searchV1 = defineService("search/v1", {
  methods: { open: true, sources: true, catalog: { timeoutMs: 5_000 }, query: { timeoutMs: 5_000 }, run: { timeoutMs: 15_000 } },
  events: { changed: true, results: true, open: true },
});
