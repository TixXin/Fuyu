export function minisignSignature(trusted) {
  return Buffer.from([
    "untrusted comment: signature from tauri secret key",
    "RUTJSEnT5QAut3Ygvq/Wa25qowRm4v08N+SiWwSvR18T80ik6/oJ6CehThjZLwuYtUn0GYwWjzUa4wZnyIlXSwBavGICw1ra+wY=",
    `trusted comment: ${trusted}`,
    "Ex4bu+wemjFf748zrPW+T1vkHis9t7Nesndq/zAFXp3TC0GBNqej0wjtepbbJt3wxjqonYlePxUPWqUvgCVnAg==",
    "",
  ].join("\n")).toString("base64");
}
