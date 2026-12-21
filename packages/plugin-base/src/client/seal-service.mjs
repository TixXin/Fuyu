export function sealService(instance) {
  for (const key of Reflect.ownKeys(instance)) {
    const desc = Object.getOwnPropertyDescriptor(instance, key);
    if (!desc || !desc.configurable) continue;
    if (key === "ctx") {
      Object.defineProperty(instance, key, { ...desc, writable: false, configurable: true });
    } else if ("value" in desc) {
      Object.defineProperty(instance, key, { ...desc, writable: false, configurable: false });
    } else {
      Object.defineProperty(instance, key, { ...desc, configurable: false });
    }
  }
  return Object.preventExtensions(instance);
}
