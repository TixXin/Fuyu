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
      NSBonjourServices: ["_fuyu-remote._tcp"],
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
  locales: {
    "zh-Hans": {
      ios: {
        CFBundleDisplayName: "浮屿",
        NSLocalNetworkUsageDescription: "浮屿要通过局域网连接你的电脑，才能显示 AI 会话、审批和待办。",
        NSCameraUsageDescription: "浮屿用相机扫描电脑上显示的配对码。",
      },
    },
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
    ["expo-camera", { cameraPermission: camera, microphonePermission: false, recordAudioAndroid: false }],
    "react-native-quick-crypto",
    ["expo-build-properties", { android: { usesCleartextTraffic: true } }],
  ],
};

export default config;
