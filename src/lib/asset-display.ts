import type { AssetInfo } from "../types";

/** Rules have generated names; the first body line reads better in lists. */
export function assetTitle(asset: AssetInfo): string {
  if (asset.kind !== "rule") return asset.name;
  const firstLine = asset.detail?.trim().split(/\r?\n/)[0];
  return firstLine || asset.name;
}
