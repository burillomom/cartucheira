import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppStateSnapshot,
  ColdTransferProgress,
  HomelabServerHealth,
  MoveProgress,
  RemoteQueueItem,
} from "../types";

export function useCartridgeBay() {
  const [state, setState] = useState<AppStateSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [moveProgress, setMoveProgress] = useState<MoveProgress | null>(null);
  const [coldProgress, setColdProgress] = useState<ColdTransferProgress | null>(null);
  const [homelabHealth, setHomelabHealth] = useState<HomelabServerHealth | null>(null);
  const [pendingQueue, setPendingQueue] = useState<RemoteQueueItem[]>([]);
  const [toast, setToast] = useState<{ msg: string; kind: "ok" | "warn" | "error" } | null>(null);

  const showToast = useCallback((msg: string, kind: "ok" | "warn" | "error" = "ok") => {
    setToast({ msg, kind });
    setTimeout(() => {
      setToast((prev) => (prev?.msg === msg ? null : prev));
    }, 4500);
  }, []);

  const refresh = useCallback(async (silent = false) => {
    if (!silent) setRefreshing(true);
    try {
      const snap = await invoke<AppStateSnapshot>("get_app_state");
      setState(snap);
      setError(null);
      return snap;
    } catch (e) {
      setError(String(e));
      return null;
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  const refreshHomelab = useCallback(async () => {
    try {
      const h = await invoke<HomelabServerHealth>("cmd_check_homelab_health");
      setHomelabHealth(h);
      if (h.online) {
        const q = await invoke<RemoteQueueItem[]>("cmd_fetch_remote_queue");
        setPendingQueue(q);
      } else {
        setPendingQueue([]);
      }
      return h;
    } catch {
      return null;
    }
  }, []);

  useEffect(() => {
    refresh();
    refreshHomelab();
    const unlistenDrives = listen("drives-changed", () => {
      refresh(true);
    });
    const unlistenMove = listen<MoveProgress>("move-progress", (e) => {
      setMoveProgress(e.payload);
      if (e.payload.status === "done") {
        setTimeout(() => setMoveProgress(null), 3500);
        refresh(true);
      }
    });
    const unlistenCold = listen<ColdTransferProgress>("cold-transfer-progress", (e) => {
      setColdProgress(e.payload);
      if (e.payload.status === "done" || e.payload.status === "error") {
        setTimeout(() => setColdProgress(null), 4000);
        refresh(true);
        refreshHomelab();
      }
    });
    const timer = setInterval(refreshHomelab, 30000);
    return () => {
      unlistenDrives.then((fn) => fn());
      unlistenMove.then((fn) => fn());
      unlistenCold.then((fn) => fn());
      clearInterval(timer);
    };
  }, [refresh, refreshHomelab]);

  return {
    state,
    setState,
    loading,
    refreshing,
    error,
    moveProgress,
    setMoveProgress,
    coldProgress,
    homelabHealth,
    pendingQueue,
    refreshHomelab,
    toast,
    showToast,
    refresh,
  };
}
