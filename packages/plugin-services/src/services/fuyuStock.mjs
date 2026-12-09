import { defineService } from "../define.mjs";

export const fuyuStockV1 = defineService("fuyu.stock/v1", {
  methods: {
    watchlist: true,
    quotes: true,
  },
  events: {
    changed: true,
  },
});
