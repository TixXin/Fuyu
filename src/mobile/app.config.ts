import type { ExpoConfig } from "expo/config";

const usage = {
  en: {
    NSLocalNetworkUsageDescription: "Fuyu connects to your computer on the local network to show your AI sessions, approvals and todos.",
    NSCameraUsageDescription: "Fuyu uses the camera to scan the pairing code shown on your computer.",
    NSPhotoLibraryUsageDescription: "Fuyu lets you pick photos and videos to put on your computer's file shelf.",
    NSMicrophoneUsageDescription: "Fuyu records only while you use voice input, to turn what you say into a message you can edit before sending.",
    NSSpeechRecognitionUsageDescription: "Fuyu turns your speech into text for messages to your AI sessions. Apple may process the audio on its servers.",
    NSFaceIDUsageDescription: "Fuyu can check with Face ID that it is you before you approve something on your computer.",
  },
  zh: {
    NSLocalNetworkUsageDescription: "浮屿要通过局域网连接你的电脑，才能显示 AI 会话、审批和待办。",
    NSCameraUsageDescription: "浮屿用相机扫描电脑上显示的配对码。",
    NSPhotoLibraryUsageDescription: "浮屿让你挑选照片和视频，放到电脑的文件架上。",
    NSMicrophoneUsageDescription: "浮屿只在你用语音输入时录音，把说的话转成文字，发送前可以改。",
    NSSpeechRecognitionUsageDescription: "浮屿把你说的话转成发给 AI 会话的文字，识别时苹果的服务器可能处理这段录音。",
    NSFaceIDUsageDescription: "浮屿可以在批准电脑上的操作前，先用面容 ID 确认是你本人。",
  },
};

const pushText = {
  en: { "fuyu.push.title": "Fuyu", "fuyu.push.body": "Something on your computer needs you" },
  zh: { "fuyu.push.title": "浮屿", "fuyu.push.body": "电脑上有事等你处理" },
};

const bundleIdentifier = "com.tixxin.fuyu.mobile";
const ownKeychain = `$(AppIdentifierPrefix)${bundleIdentifier}`;
const sharedKeychain = `${ownKeychain}.shared`;

const reasons = (type: string, ...codes: string[]) => ({ NSPrivacyAccessedAPIType: `NSPrivacyAccessedAPICategory${type}`, NSPrivacyAccessedAPITypeReasons: codes });

const release = {
  version: "0.1.0",
  iosBuildNumber: 2,
  androidVersionCode: 1,
};

const isWebBuild = process.argv.some((arg) => arg === "web" || arg === "--web" || arg === "--platform=web");
const webBaseUrl = process.env.FUYU_WEB_BASE_URL ?? (isWebBuild ? "/remote" : undefined);

const config: ExpoConfig = {
  name: "Fuyu",
  slug: "fuyu-mobile",
  scheme: "fuyu",
  version: process.env.FUYU_MOBILE_VERSION ?? release.version,
  orientation: "portrait",
  icon: "./assets/icon.png",
  userInterfaceStyle: "automatic",
  ios: {
    bundleIdentifier,
    buildNumber: process.env.FUYU_IOS_BUILD_NUMBER ?? String(release.iosBuildNumber),
    appleTeamId: process.env.FUYU_APPLE_TEAM_ID,
    supportsTablet: false,
    infoPlist: {
      ...usage.en,
      NSBonjourServices: ["_fuyu-remote._tcp"],
      NSAppTransportSecurity: { NSAllowsLocalNetworking: true },
      NSSupportsLiveActivities: true,
      NSSupportsLiveActivitiesFrequentUpdates: true,
      FuyuKeychainOwnGroup: ownKeychain,
      FuyuKeychainSharedGroup: sharedKeychain,
    },
    entitlements: {
      "keychain-access-groups": [ownKeychain, sharedKeychain],
    },
    privacyManifests: {
      NSPrivacyAccessedAPITypes: [
        reasons("UserDefaults", "CA92.1"),
        reasons("FileTimestamp", "C617.1", "0A2A.1", "3B52.1"),
        reasons("SystemBootTime", "35F9.1"),
        reasons("DiskSpace", "E174.1", "85F4.1"),
      ],
      NSPrivacyCollectedDataTypes: [
        {
          NSPrivacyCollectedDataType: "NSPrivacyCollectedDataTypeDeviceID",
          NSPrivacyCollectedDataTypeLinked: false,
          NSPrivacyCollectedDataTypeTracking: false,
          NSPrivacyCollectedDataTypePurposes: ["NSPrivacyCollectedDataTypePurposeAppFunctionality"],
        },
      ],
      NSPrivacyTracking: false,
    },
  },
  android: {
    package: bundleIdentifier,
    versionCode: Number(process.env.FUYU_ANDROID_VERSION_CODE ?? release.androidVersionCode),
    googleServicesFile: process.env.FUYU_GOOGLE_SERVICES_FILE,
    adaptiveIcon: {
      backgroundColor: "#03101F",
      foregroundImage: "./assets/android-icon-foreground.png",
      backgroundImage: "./assets/android-icon-background.png",
      monochromeImage: "./assets/android-icon-monochrome.png",
    },
    predictiveBackGestureEnabled: false,
  },
  locales: {
    en: { ios: { "Localizable.strings": pushText.en } },
    "zh-Hans": { ios: { CFBundleDisplayName: "浮屿", ...usage.zh, "Localizable.strings": pushText.zh } },
  },
  web: {
    favicon: "./assets/favicon.png",
    output: "single",
  },
  experiments: {
    ...(webBaseUrl ? { baseUrl: webBaseUrl } : {}),
    typedRoutes: true,
  },
  plugins: [
    ["expo-dev-client", { addGeneratedScheme: process.env.FUYU_STORE_BUILD !== "1" }],
    ["expo-router", { sitemap: false }],
    "expo-localization",
    "expo-secure-store",
    ["expo-camera", { cameraPermission: usage.en.NSCameraUsageDescription, microphonePermission: usage.en.NSMicrophoneUsageDescription, recordAudioAndroid: false }],
    [
      "expo-image-picker",
      { photosPermission: usage.en.NSPhotoLibraryUsageDescription, cameraPermission: usage.en.NSCameraUsageDescription, microphonePermission: usage.en.NSMicrophoneUsageDescription },
    ],
    "expo-sharing",
    ["expo-speech-recognition", { microphonePermission: usage.en.NSMicrophoneUsageDescription, speechRecognitionPermission: usage.en.NSSpeechRecognitionUsageDescription }],
    ["expo-local-authentication", { faceIDPermission: usage.en.NSFaceIDUsageDescription }],
    ["expo-notifications", { icon: "./assets/android-icon-monochrome.png", defaultChannel: "fuyu.activity" }],
    "react-native-quick-crypto",
    "./plugins/withAndroidHardening.cjs",
    "@bacons/apple-targets",
  ],
};

export default config;
