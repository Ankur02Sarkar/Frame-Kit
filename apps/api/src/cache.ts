export interface CacheLike {
  match(request: Request): Promise<Response | undefined>;
  put(request: Request, response: Response): Promise<void>;
}

export interface CacheEntry<T> {
  storedAt: number;
  data: T;
}

export const FRESH_TTL_MS = 15 * 60 * 1000;
export const STALE_TTL_MS = 24 * 60 * 60 * 1000;

export function cacheKeyRequest(key: string): Request {
  return new Request(
    `https://framekit-api.internal/cache/${encodeURIComponent(key)}`,
    {
      method: "GET",
    },
  );
}

export async function readCache<T>(
  cache: CacheLike | null,
  key: string,
): Promise<CacheEntry<T> | null> {
  if (!cache) return null;
  try {
    const cached = await cache.match(cacheKeyRequest(key));
    if (!cached) return null;
    const entry = (await cached.json()) as CacheEntry<T>;
    if (
      !entry ||
      typeof entry.storedAt !== "number" ||
      !Number.isFinite(entry.storedAt) ||
      !("data" in entry)
    ) {
      return null;
    }
    return entry;
  } catch {
    return null;
  }
}

export async function writeCache<T>(
  cache: CacheLike | null,
  key: string,
  entry: CacheEntry<T>,
): Promise<void> {
  if (!cache) return;
  try {
    await cache.put(
      cacheKeyRequest(key),
      new Response(JSON.stringify(entry), {
        headers: {
          "content-type": "application/json",
          // The cache wrapper controls freshness using storedAt; keep the CF entry around long
          // enough to serve stale-if-error responses.
          "cache-control": "public, max-age=86400",
        },
      }),
    );
  } catch {
    // Cache writes are best effort.
  }
}

/** Small deterministic non-cryptographic hash used for ETag values. */
export function etagFor(text: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x01000193;
  for (let i = 0; i < text.length; i += 1) {
    const code = text.charCodeAt(i);
    h1 = Math.imul(h1 ^ code, 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ (code + i), 0x85ebca6b) >>> 0;
  }
  return `"fk-${h1.toString(16).padStart(8, "0")}${h2.toString(16).padStart(8, "0")}"`;
}
