import { useState } from "react";
import { Play, PlugZap } from "lucide-react";
import type { EmulatorInfo, Game } from "../types";
import { formatBytes, platformLabel } from "../utils/format";
import { PosterArt } from "./PosterArt";

interface Props {
  games: Game[];
  emulators: EmulatorInfo[];
  onSelectGame: (g: Game) => void;
  onLaunchGame: (g: Game) => void;
}

export function EmulatorVault({ games, emulators, onSelectGame, onLaunchGame }: Props) {
  const [selectedPlat, setSelectedPlat] = useState<string>("all");
  const emuGames = games.filter((g) => g.source === "emulator");
  const platforms = Array.from(new Set(emuGames.map((g) => g.platform)));
  const visible =
    selectedPlat === "all" ? emuGames : emuGames.filter((g) => g.platform === selectedPlat);

  return (
    <div className="space-y-8">
      <div className="border-b border-rule pb-5">
        <h1 className="cb-head text-3xl text-ink">Emuladores</h1>
        <p className="text-sm text-muted mt-1.5">
          ROMs separadas do catálogo PC, ligadas ao Ryujinx (Ryubing), Azahar e EmuDeck.
        </p>
      </div>

      {/* Emulator summary row parted by hairlines (no cards) */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 border-t border-b border-rule">
        {emulators.map((emu, idx) => {
          const active = selectedPlat === emu.platform;
          return (
            <button
              key={emu.id}
              type="button"
              onClick={() => setSelectedPlat(active ? "all" : emu.platform)}
              className={`text-left p-5 cursor-pointer transition-colors duration-150 ${
                idx > 0 ? "sm:border-l border-rule" : ""
              } ${active ? "bg-paper-3" : "hover:bg-paper-2"}`}
            >
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-xs text-muted">{emu.kind}</span>
                <span className={`text-xs ${emu.installed ? "text-ok" : "text-muted"}`}>
                  {emu.installed ? "Instalado" : "Ausente"}
                </span>
              </div>
              <div className="cb-fig text-3xl text-ink mt-3">{emu.game_count}</div>
              <div className="text-sm font-medium text-ink mt-1">{emu.name}</div>
              <div className="text-xs text-muted mt-0.5">{platformLabel(emu.platform)}</div>
            </button>
          );
        })}
      </div>

      {platforms.length > 0 && (
        <div className="flex gap-1 flex-wrap" role="tablist" aria-label="Filtrar por console">
          <button
            type="button"
            role="tab"
            aria-selected={selectedPlat === "all"}
            onClick={() => setSelectedPlat("all")}
            className={`h-8 px-3 text-xs font-medium whitespace-nowrap cursor-pointer transition-colors duration-150 ${
              selectedPlat === "all"
                ? "cb-chip-active"
                : "bg-paper-2 text-muted hover:bg-paper-3 hover:text-ink"
            }`}
          >
            Todos ({emuGames.length})
          </button>
          {platforms.map((p) => (
            <button
              key={p}
              type="button"
              role="tab"
              aria-selected={selectedPlat === p}
              onClick={() => setSelectedPlat(p)}
              className={`h-8 px-3 text-xs font-medium whitespace-nowrap cursor-pointer transition-colors duration-150 ${
                selectedPlat === p
                  ? "cb-chip-active"
                  : "bg-paper-2 text-muted hover:bg-paper-3 hover:text-ink"
              }`}
            >
              {platformLabel(p)} ({emuGames.filter((g) => g.platform === p).length})
            </button>
          ))}
        </div>
      )}

      {visible.length === 0 ? (
        <div className="py-16 border-t border-b border-rule text-center">
          <p className="text-base text-ink font-medium">Nenhuma ROM neste console.</p>
          <p className="text-sm text-muted mt-1">
            Conecte seu SSD de emuladores para escanear novas ROMs automaticamente.
          </p>
        </div>
      ) : (
        <div className="cb-poster-grid">
          {visible.map((g, idx) => {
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
                <div className="p-3 min-w-0">
                  <h2 className="text-sm font-medium text-ink truncate">{g.title}</h2>
                  <div className="flex items-center justify-between gap-2 text-xs text-muted mt-1">
                    <span className="truncate">{g.drive_nickname || g.drive_id}</span>
                    <span className="cb-num shrink-0">{formatBytes(g.size_bytes)}</span>
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
