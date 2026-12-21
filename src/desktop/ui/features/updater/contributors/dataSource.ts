import rawContributors from "./data/contributors.json";
import { normalizeContributorsDataset } from "./contributorsData.ts";
import type { ContributorsDataset } from "./types.ts";

const BUNDLED_DATASET = normalizeContributorsDataset(rawContributors);
let datasetOverride: ContributorsDataset | null = null;

export function getContributorsDataset(): ContributorsDataset {
  return datasetOverride ?? BUNDLED_DATASET;
}

export function setContributorsDataset(dataset: ContributorsDataset | null): void {
  datasetOverride = dataset;
}
