export const SAMPLE_QR = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

export function stubCommunityFetch() {
  const originalFetch = window.fetch.bind(window);
  window.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    if (url.includes("community.json")) {
      return new Response(
        JSON.stringify({
          version: 1,
          updatedAt: "2026-11-25",
          groups: [
            {
              id: "wechat-users",
              platform: "wechat",
              name: { "zh-CN": "浮屿用户交流群", en: "Fuyu users" },
              qr: "wechat-group.png",
              expiresAt: "2099-12-31",
            },
          ],
        }),
        { status: 200, headers: { "Content-Type": "application/json" } },
      );
    }
    if (url.startsWith("https://api.github.com/") && url.includes("docs/assets/community/")) return new Response(null, { status: 404 });
    return originalFetch(input, init);
  }) as typeof window.fetch;
}
