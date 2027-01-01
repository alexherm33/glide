import type { Device, TextMessage, Transfer, TransferState } from "../../shared/types";

export interface Session {
  computer: string;
  device: Device;
  csrf: string;
  encrypted: boolean;
  maxConcurrent: number;
  transfers: Transfer[];
  texts: TextMessage[];
}

export interface Accepted {
  id: string;
  received: number;
  state: TransferState;
}

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    readonly received?: number,
  ) {
    super(code);
  }
}

let csrf = "";

async function request(
  path: string,
  init: RequestInit & { timeout?: number } = {},
): Promise<Response> {
  const { timeout, ...options } = init;
  const controller = new AbortController();
  const timer = timeout ? setTimeout(() => controller.abort(), timeout) : undefined;
  const headers = new Headers(options.headers);
  if (csrf) headers.set("x-glide-csrf", csrf);
  try {
    const response = await fetch(path, {
      credentials: "same-origin",
      cache: "no-store",
      signal: controller.signal,
      ...options,
      headers,
    });
    if (response.ok) return response;
    const body = (await response.json().catch(() => ({}))) as { error?: string; received?: number };
    throw new ApiError(response.status, body.error ?? "other", body.received);
  } finally {
    clearTimeout(timer);
  }
}

const json = (method: string, body: unknown): RequestInit => ({
  method,
  headers: { "content-type": "application/json" },
  body: JSON.stringify(body),
});

export const api = {
  async session(): Promise<Session> {
    const session = (await (await request("/api/session", { timeout: 8000 })).json()) as Session;
    csrf = session.csrf;
    return session;
  },

  resume: () => request("/api/resume", { method: "POST", timeout: 8000 }),

  async pair(token: string) {
    const body = { token, touch: navigator.maxTouchPoints > 1 };
    const response = await request("/api/pair", { ...json("POST", body), timeout: 10_000 });
    return (await response.json()) as {
      id: string;
      secret: string;
      code: string;
      computer: string;
      expiresAt: number;
    };
  },

  async pollPairing(id: string, secret: string) {
    const response = await request(`/api/pair/${id}`, {
      headers: { "x-glide-pairing": secret },
      timeout: 30_000,
    });
    return ((await response.json()) as { state: "waiting" | "denied" | "approved" }).state;
  },

  leave: () => request("/api/session", { method: "DELETE" }),

  text: (text: string) => request("/api/texts", json("POST", { text })),

  async createUploads(files: { path: string; size: number; modified: number }[]) {
    return (await (await request("/api/uploads", json("POST", { files }))).json()) as Accepted[];
  },

  async chunk(id: string, offset: number, body: Blob, signal: AbortSignal) {
    const response = await request(`/api/uploads/${id}?offset=${offset}`, {
      method: "PUT",
      headers: { "content-type": "application/octet-stream" },
      body,
      signal,
    });
    return ((await response.json()) as { received: number }).received;
  },

  complete: (id: string, sha256: string | null) =>
    request(`/api/uploads/${id}/complete`, json("POST", { sha256 })),

  act: (id: string, action: "cancel" | "pause" | "resume" | "retry") =>
    request(`/api/transfers/${id}/${action}`, { method: "POST" }),

  clearFinished: () => request("/api/transfers/finished", { method: "DELETE" }),

  async bundle(ids: string[]): Promise<string> {
    const response = await request("/api/bundles", json("POST", { ids }));
    return `/api/bundles/${((await response.json()) as { id: string }).id}`;
  },
};
