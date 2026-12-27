import { convertFileSrc } from "@tauri-apps/api/core";
import type { Game } from "../types";

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val >= 100 || idx === 0 ? val.toFixed(0) : val.toFixed(1)}\u00a0${units[idx]}`;
}

export function formatPlaytime(minutes: number): string {
  if (!minutes || minutes <= 0) return "Nunca jogado";
  if (minutes < 60) return `${minutes}\u00a0min`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

export function formatUsbSpeed(mbps?: number | null): string | null {
  if (!mbps) return null;
  if (mbps >= 20000) return "USB 20\u00a0Gbps";
  if (mbps >= 10000) return "USB 10\u00a0Gbps";
  if (mbps >= 5000) return "USB 5\u00a0Gbps";
  if (mbps >= 480) return "USB 2.0 (480\u00a0Mbps)";
  return `${mbps}\u00a0Mbps`;
}

export function sourceLabel(source: string): string {
  switch (source) {
    case "steam":
      return "Steam";
    case "heroic_epic":
      return "Epic";
    case "heroic_gog":
      return "GOG";
    case "heroic_amazon":
      return "Amazon";
    case "hydra":
      return "Hydra";
    case "steam_shortcut":
      return "Atalho Steam";
    case "emulator":
      return "Emulador";
    default:
      return "PC";
  }
}

export function platformLabel(platform: string): string {
  switch (platform) {
    case "switch":
      return "Nintendo Switch";
    case "3ds":
      return "Nintendo 3DS";
    case "ps2":
      return "PlayStation 2";
    case "gc":
      return "GameCube / Wii";
    case "ps3":
      return "PlayStation 3";
    case "ps1":
      return "PlayStation 1";
    case "snes":
      return "Super Nintendo";
    case "gba":
      return "Game Boy Advance";
    case "n64":
      return "Nintendo 64";
    case "wiiu":
      return "Nintendo Wii U";
    case "psp":
      return "PlayStation Portable";
    default:
      return platform.toUpperCase();
  }
}

function pushUnique(out: string[], value: string | null | undefined) {
  if (value && !out.includes(value)) {
    out.push(value);
  }
}

export function resolveGameCoverCandidates(game: Game): string[] {
  const out: string[] = [];
  if (game.local_cover_path) {
    try {
      pushUnique(out, convertFileSrc(game.local_cover_path));
    } catch {
      // Ignore asset conversion failure and fall back to remote URL
    }
  }
  pushUnique(out, game.cover_url);
  if (game.cover_url && game.cover_url.includes("/coverHQ/")) {
    pushUnique(out, game.cover_url.replace("/coverHQ/", "/cover/"));
  }
  return out;
}

export function resolveGameHeroCandidates(game: Game): string[] {
  const out: string[] = [];
  if (game.local_hero_path) {
    try {
      pushUnique(out, convertFileSrc(game.local_hero_path));
    } catch {
      // Ignore asset conversion failure and fall back to remote URL
    }
  }
  pushUnique(out, game.hero_url);
  for (const c of resolveGameCoverCandidates(game)) {
    pushUnique(out, c);
  }
  return out;
}

export function resolveGameCover(game: Game): string | null {
  return resolveGameCoverCandidates(game)[0] || null;
}

export function resolveGameHero(game: Game): string | null {
  return resolveGameHeroCandidates(game)[0] || null;
}

export function formatRelativeDate(iso?: string | null): string {
  if (!iso) return "Nunca";
  const d = new Date(iso);
  if (isNaN(d.getTime())) return iso;
  return d.toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}
