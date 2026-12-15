import type { clipActionsZh } from "./clipActionsZh.ts";

export const clipActionsEn: Record<keyof typeof clipActionsZh, string> = {
  clipSendImage: "Send image to computer clipboard",
  clipSendImageTitle: "Choose a photo to send",
  clipSendImageBody: "Pick a photo to put on your computer's clipboard so you can paste it right away.",
  clipSendImageLibrary: "Choose from library",
  clipSendImageCamera: "Take photo",
  clipSendingImage: "Sending image {percent}%",
  clipSentImage: "Image copied to computer's clipboard",
  clipImageTooLarge: "This photo is over the current network limit ({max}). Pick a smaller photo, or join the same Wi-Fi as your computer and try again.",
  clipImageTooWide: "This photo is over 4096 pixels on one side. Pick a smaller photo or crop it first.",
  clipImageUnsupportedFormat: "This photo format can't be sent yet. Please pick a standard photo and try again.",
  clipImageEmpty: "Couldn't read that photo. Please pick another one.",
  clipImageInvalid: "The computer couldn't read that photo. Please try a different image.",
  clipImageBusy: "Another image is still being sent. Wait for it to finish and try again.",
  clipImageCameraDeniedTitle: "Camera access needed",
  clipImageCameraDeniedBody: "Camera access is turned off. Turn it on for Fuyu in system settings, or choose from your photo library instead.",
  clipFeatureUnsupported: "Fuyu on your computer is too old for this feature. Update Fuyu on the computer and try again.",
  auditCopyImage: "send image to computer",
};
