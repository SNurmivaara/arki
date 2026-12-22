import { noteServerBuild } from "./updates";

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

export async function api<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  noteServerBuild(res.headers.get("x-arki-build"));
  if (!res.ok) {
    let message = res.statusText;
    try {
      message = (await res.json()).error ?? message;
    } catch {
      // not JSON
    }
    throw new ApiError(res.status, message);
  }
  return res.json() as Promise<T>;
}

export type Me = {
  device_id: string;
  member_id: string;
  digest_enabled: boolean;
  digest_time: string;
  has_push: boolean;
  vapid_public_key: string | null;
};

export type DeviceInfo = {
  id: string;
  name: string;
  member_name: string;
  created_at: string;
  last_seen_at: string;
  this_device: boolean;
};

export type PairCode = { code: string; url: string; expires_at: string; qr_svg: string };
