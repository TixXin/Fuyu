const path = require("node:path");
const { getDefaultConfig } = require("expo/metro-config");

const config = getDefaultConfig(__dirname);
const sharedPackages = ["mobile-client"].map((name) => path.resolve(__dirname, "../../packages", name));

config.watchFolders = [...(config.watchFolders ?? []), ...sharedPackages];
if (!config.resolver.sourceExts.includes("mjs")) config.resolver.sourceExts.push("mjs");

module.exports = config;
