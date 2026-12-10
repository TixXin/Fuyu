import type { ExpoConfig } from "expo/config";

const localNetwork = "Fuyu connects to your computer on the local network to show your AI sessions, approvals and todos.";
const camera = "Fuyu uses the camera to scan the pairing code shown on your computer.";

const config: ExpoConfig = {
  name: "Fuyu",
  slug: "fuyu-mobile",
  scheme: "fuyu",
  version: "0.1.0",
  orientation: "portrait",
  icon: "./assets/icon.png",
  userInterfaceStyle: "automatic",
  ios: {
    bundleIdentifier: "com.tixxin.fuyu.mobile",
    supportsTablet: true,
    infoPlist: {
      NSLocalNetworkUsageDescription: localNetwork,
      NSCameraUsageDescription: camera,
      NSAppTransportSecurity: { NSAllowsLocalNetworking: true },
    },
  },
  android: {
    package: "com.tixxin.fuyu.mobile",
    adaptiveIcon: {
      backgroundColor: "#03101F",
      foregroundImage: "./assets/android-icon-foreground.png",
      backgroundImage: "./assets/android-icon-background.png",
      monochromeImage: "./assets/android-icon-monochrome.png",
    },
    predictiveBackGestureEnabled: false,
  },
  web: {
    favicon: "./assets/favicon.png",
    output: "single",
  },
  experiments: {
    baseUrl: process.env.FUYU_WEB_BASE_URL ?? "/remote",
    typedRoutes: true,
  },
  plugins: [
    "expo-router",
    "expo-localization",
    "expo-secure-store",
    "react-native-quick-crypto",
    ["expo-build-properties", { android: { usesCleartextTraffic: true } }],
  ],
};

export default config;
