import { useEffect, useMemo, useState } from "react";
import type { Game } from "../types";
import {
  platformLabel,
  resolveGameCoverCandidates,
  sourceLabel,
} from "../utils/format";

interface Props {
  game: Game;
  eager?: boolean;
  priority?: boolean;
}

export function PosterArt({ game, eager = false, priority = false }: Props) {
  const candidates = useMemo(
    () => resolveGameCoverCandidates(game),
    [game.id, game.local_cover_path, game.cover_url]
  );
  const [idx, setIdx] = useState(0);

  useEffect(() => {
    setIdx(0);
  }, [game.id, game.local_cover_path, game.cover_url]);

  const src = candidates[idx];

  if (src) {
    return (
      <img
        src={src}
        alt={game.title}
        width={300}
        height={450}
        loading={eager ? "eager" : "lazy"}
        decoding="async"
        fetchPriority={priority ? "high" : undefined}
        onError={() => setIdx((n) => n + 1)}
        className={`w-full h-full object-cover ${
          game.is_online ? "" : "opacity-60 grayscale-[0.45]"
        }`}
      />
    );
  }

  return (
    <div className="w-full h-full flex flex-col justify-end p-4 pb-16 bg-paper-3">
      <span className="cb-head text-lg text-ink leading-tight line-clamp-3">
        {game.title}
      </span>
      <span className="text-xs text-muted mt-1.5">
        {game.source === "emulator" ? platformLabel(game.platform) : sourceLabel(game.source)}
      </span>
    </div>
  );
}
