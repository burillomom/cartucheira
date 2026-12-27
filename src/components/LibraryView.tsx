import { useMemo, useState } from "react";
import {
  Grid,
  List,
  Play,
  PlugZap,
  Search,
} from "lucide-react";
import type { Game } from "../types";
import {
  formatBytes,
  formatPlaytime,
  platformLabel,
  sourceLabel,
} from "../utils/format";
import { PosterArt } from "./PosterArt";

interface Props {
  games: Game[];
  selectedDriveId: string | null;
  onSelectGame: (game: Game) => void;
  onLaunchGame: (game: Game) => void;
  consoleMode: boolean;
}

type SourceFilter = "all" | "online" | "steam" | "heroic" | "hydra" | "emulator" | "favorites";
type SortBy = "status" | "title" | "size" | "playtime";

export function LibraryView({
  games,
  selectedDriveId,
  onSelectGame,
  onLaunchGame,
}: Props) {
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<SourceFilter>("all");
  const [sortBy, setSortBy] = useState<SortBy>("status");
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    let list = games.filter((g) => {
      if (selectedDriveId && g.drive_id !== selectedDriveId) return false;
      if (
        q &&
        !g.title.toLowerCase().includes(q) &&
        !(g.drive_nickname || "").toLowerCase().includes(q)
      ) {
        return false;
      }
      if (filter === "online" && !g.is_online) return false;
      if (filter === "steam" && g.source !== "steam" && g.source !== "steam_shortcut") return false;
      if (filter === "heroic" && !g.source.startsWith("heroic")) return false;
      if (filter === "hydra" && g.source !== "hydra") return false;
      if (filter === "emulator" && g.source !== "emulator") return false;
      if (filter === "favorites" && !g.is_favorite) return false;
      return true;
    });

    list = [...list].sort((a, b) => {
      if (sortBy === "status") {
        if (a.is_online !== b.is_online) return a.is_online ? -1 : 1;
        return a.title.localeCompare(b.title);
      }
      if (sortBy === "size") return b.size_bytes - a.size_bytes;
      if (sortBy === "playtime") return b.playtime_minutes - a.playtime_minutes;
      return a.title.localeCompare(b.title);
    });
    return list;
  }, [games, selectedDriveId, search, filter, sortBy]);

  const filterChips: { id: SourceFilter; label: string }[] = [
    { id: "all", label: "Todos" },
    { id: "online", label: "Disponíveis" },
    { id: "steam", label: "Steam" },
    { id: "heroic", label: "Heroic" },
    { id: "hydra", label: "Hydra" },
    { id: "emulator", label: "Emuladores" },
    { id: "favorites", label: "Favoritos" },
  ];

  const onlineCount = filtered.filter((g) => g.is_online).length;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4 border-b border-rule pb-5">
        <div>
          <h1 className="cb-head text-3xl text-ink">Biblioteca</h1>
          <p className="text-sm text-muted mt-1.5 cb-num">
            {filtered.length} {filtered.length === 1 ? "jogo" : "jogos"}, {onlineCount}{" "}
            {onlineCount === 1 ? "disponível agora" : "disponíveis agora"}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative">
            <Search className="w-4 h-4 absolute left-3 top-1/2 -translate-y-1/2 text-muted pointer-events-none" />
            <input
              type="search"
              aria-label="Buscar jogo ou drive"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Buscar jogo ou drive…"
              className="cb-input pl-9 w-60"
            />
          </div>

          <select
            aria-label="Ordenar jogos"
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as SortBy)}
            className="cb-input cursor-pointer"
          >
            <option value="status">Status e nome</option>
            <option value="title">Nome (A–Z)</option>
            <option value="size">Maior tamanho</option>
            <option value="playtime">Mais jogados</option>
          </select>

          <div className="flex border border-rule-2">
            <button
              type="button"
              aria-label="Visualizar em grade"
              aria-pressed={viewMode === "grid"}
              onClick={() => setViewMode("grid")}
              className={`h-9 w-9 flex items-center justify-center cursor-pointer transition-colors duration-150 ${
                viewMode === "grid"
                  ? "cb-chip-active"
                  : "bg-transparent text-muted hover:bg-paper-3 hover:text-ink"
              }`}
            >
              <Grid className="w-4 h-4" />
            </button>
            <button
              type="button"
              aria-label="Visualizar em lista"
              aria-pressed={viewMode === "list"}
              onClick={() => setViewMode("list")}
              className={`h-9 w-9 flex items-center justify-center cursor-pointer transition-colors duration-150 ${
                viewMode === "list"
                  ? "cb-chip-active"
                  : "bg-transparent text-muted hover:bg-paper-3 hover:text-ink"
              }`}
            >
              <List className="w-4 h-4" />
            </button>
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-1" role="tablist" aria-label="Filtrar por fonte">
        {filterChips.map((chip) => {
          const active = filter === chip.id;
          return (
            <button
              key={chip.id}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setFilter(chip.id)}
              className={`h-8 px-3 text-xs font-medium whitespace-nowrap cursor-pointer transition-colors duration-150 ${
                active
                  ? "cb-chip-active"
                  : "bg-paper-2 text-muted hover:bg-paper-3 hover:text-ink"
              }`}
            >
              {chip.label}
            </button>
          );
        })}
      </div>

      {filtered.length === 0 ? (
        <div className="py-20 border-t border-b border-rule text-center">
          <p className="text-base text-ink font-medium">Nenhum jogo neste filtro.</p>
          <p className="text-sm text-muted mt-1">Conecte um SSD externo ou limpe a busca acima.</p>
        </div>
      ) : viewMode === "grid" ? (
        <div className="cb-poster-grid">
          {filtered.map((g, idx) => {
            return (
              <article
                key={g.id}
                tabIndex={0}
                onClick={() => onSelectGame(g)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") onSelectGame(g);
                }}
                className="cb-poster-card group"
              >
                <div className="relative aspect-[2/3] w-full overflow-hidden bg-paper-3">
                  <PosterArt game={g} eager={idx < 6} priority={idx === 0} />

                  <div className="cb-poster-action absolute inset-x-0 bottom-0 p-2 bg-paper/90 flex justify-center">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onLaunchGame(g);
                      }}
                      className={`cb-btn cb-btn-sm w-full ${
                        g.is_online ? "cb-btn-primary" : "cb-btn-secondary"
                      }`}
                    >
                      {g.is_online ? (
                        <>
                          <Play className="w-3.5 h-3.5 fill-current" /> Jogar
                        </>
                      ) : (
                        <>
                          <PlugZap className="w-3.5 h-3.5" /> Conectar SSD
                        </>
                      )}
                    </button>
                  </div>
                </div>

                <div className="p-3 flex flex-col gap-1 min-w-0">
                  <div className="flex items-start justify-between gap-2">
                    <h2 className="text-sm font-medium text-ink truncate min-w-0">{g.title}</h2>
                    {g.stale_mount_path && (
                      <span className="text-xs text-danger shrink-0">Revisar</span>
                    )}
                  </div>
                  <div className="flex items-center justify-between gap-2 text-xs text-muted">
                    <span className={`truncate ${g.is_online ? "text-ok" : ""}`}>
                      {g.drive_bay_code || "EXT"} {g.is_online ? "online" : "offline"}
                    </span>
                    <span className="cb-num shrink-0">{formatBytes(g.size_bytes)}</span>
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      ) : (
        <div className="overflow-x-auto">
          <table className="cb-table">
            <thead>
              <tr>
                <th>Jogo</th>
                <th>Fonte</th>
                <th>Drive</th>
                <th>Estado</th>
                <th>Tamanho</th>
                <th>Tempo jogado</th>
                <th className="text-right">Ação</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((g) => (
                <tr key={g.id} onClick={() => onSelectGame(g)} className="cursor-pointer">
                  <td className="font-medium text-ink">
                    {g.title}
                    {g.synced_to_steam && (
                      <span className="ml-2 text-xs text-muted font-normal">Na Steam</span>
                    )}
                  </td>
                  <td className="text-muted">
                    {g.source === "emulator" ? platformLabel(g.platform) : sourceLabel(g.source)}
                  </td>
                  <td className="text-ink-2">{g.drive_nickname || g.drive_id}</td>
                  <td className={g.is_online ? "text-ok" : "text-muted"}>
                    {g.is_online ? "Conectado" : "Offline"}
                  </td>
                  <td className="cb-num text-muted">{formatBytes(g.size_bytes)}</td>
                  <td className="cb-num text-muted">{formatPlaytime(g.playtime_minutes)}</td>
                  <td className="text-right">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onLaunchGame(g);
                      }}
                      className={`cb-btn cb-btn-sm ${
                        g.is_online ? "cb-btn-primary" : "cb-btn-secondary"
                      }`}
                    >
                      {g.is_online ? "Jogar" : "Conectar SSD"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
