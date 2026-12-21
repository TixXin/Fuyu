const rawAvatars = import.meta.glob<string>("./data/avatars/*", { eager: true, import: "default" });

const AVATAR_URLS = new Map<string, string>();
for (const [key, url] of Object.entries(rawAvatars)) {
  const fileName = key.split("/").pop();
  if (fileName && typeof url === "string") {
    AVATAR_URLS.set(fileName, url);
  }
}

export function contributorAvatarUrl(fileName: string | null | undefined): string | null {
  if (!fileName) return null;
  return AVATAR_URLS.get(fileName) ?? null;
}
