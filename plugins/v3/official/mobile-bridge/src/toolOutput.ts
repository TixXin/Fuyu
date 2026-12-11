export const DIRECT_OUTPUT_BYTES = 256 * 1024;
export const RELAY_OUTPUT_BYTES = 32 * 1024;

export function toolOutputLimit(link: string | null | undefined, asked: number | undefined): number {
  const cap = link === "relay" || !link ? RELAY_OUTPUT_BYTES : DIRECT_OUTPUT_BYTES;
  return asked === undefined ? cap : Math.min(asked, cap);
}
