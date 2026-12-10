import { githubAvatarUrl } from "./pluginMarketModel";
import "./PluginMarket.css";

const PIXELS = { sm: 16, md: 20 } as const;

export function PublisherAvatar({ login, size = "sm" }: { login: string | null | undefined; size?: keyof typeof PIXELS }) {
  const url = githubAvatarUrl(login, PIXELS[size] * 2);
  if (!url || !login) return null;
  return (
    <span className={`market-avatar market-avatar--${size}`} aria-hidden="true" data-publisher-avatar={login.trim()}>
      <span className="market-avatar__initial">{login.trim().charAt(0).toUpperCase()}</span>
      <img className="market-avatar__img" src={url} alt="" loading="lazy" decoding="async" referrerPolicy="no-referrer" draggable={false} />
    </span>
  );
}
