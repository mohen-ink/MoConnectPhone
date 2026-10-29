import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import type { Device, LogEntry, Session, Snapshot, Store } from "./types";

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}
export const errorText = (e: unknown) => e instanceof Error ? e.message : String(e);

export function useBackend() {
  const [data, setData] = useState<Snapshot | null>(null);
  const [error, setError] = useState("");
  const reload = useCallback(async () => {
    try { setData(await call<Snapshot>("snapshot")); setError(""); }
    catch (e) { setError(errorText(e)); }
  }, []);
  useEffect(() => {
    let cancelled = false;
    const unsubscribers: (() => void)[] = [];
    const subscribe = async <T,>(name: string, update: (value: T) => void) => {
      const off = await listen<T>(name, e => { if (!cancelled) update(e.payload); });
      if (cancelled) off(); else unsubscribers.push(off);
    };
    void (async () => {
      try {
        await Promise.all([
          subscribe<Device[]>("devices-changed", devices => setData(d => d ? { ...d, devices } : d)),
          subscribe<Session[]>("sessions-changed", sessions => setData(d => d ? { ...d, sessions } : d)),
          subscribe<Store>("store-changed", store => setData(d => d ? { ...d, store } : d)),
          subscribe<string | null>("device-error", deviceError => setData(d => d ? { ...d, deviceError } : d)),
          subscribe<LogEntry>("log-entry", item => setData(d => d ? { ...d, logs: [...d.logs, item].slice(-2000) } : d)),
        ]);
        const initial = await call<Snapshot>("snapshot");
        if (!cancelled) { setData(initial); setError(""); }
      } catch (e) { if (!cancelled) setError(errorText(e)); }
    })();
    return () => { cancelled = true; unsubscribers.forEach(off => off()); };
  }, []);
  const setStore = useCallback((store: Store) => setData(d => d ? { ...d, store } : d), []);
  return { data, error, reload, setStore };
}