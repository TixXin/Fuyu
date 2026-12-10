export function shownWeChatAccount(accounts: number | null | undefined, account: string | null | undefined): string | null {
  return (accounts ?? 0) > 1 && account ? account : null;
}

export function withWeChatAccount(title: string, account: string | null): string {
  return account ? `${title} · ${account}` : title;
}
