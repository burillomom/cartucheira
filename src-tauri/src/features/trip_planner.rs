use crate::models::{Drive, Game, TripPlanResult};
use std::collections::{HashMap, HashSet};

/// "Modo Mochila": computes the minimum set of physical external SSDs required
/// to carry the selected games, plus smart consolidation suggestions.
pub fn compute_trip_plan(
    selected_game_ids: &[String],
    games: &[Game],
    drives: &[Drive],
) -> TripPlanResult {
    let id_set: HashSet<&str> = selected_game_ids.iter().map(|s| s.as_str()).collect();
    let drive_map: HashMap<&str, &Drive> = drives.iter().map(|d| (d.id.as_str(), d)).collect();

    let mut total_bytes = 0u64;
    let mut internal_games_count = 0usize;
    let mut games_by_ext_drive: HashMap<String, Vec<&Game>> = HashMap::new();

    for g in games {
        if !id_set.contains(g.id.as_str()) {
            continue;
        }
        total_bytes += g.size_bytes;
        if let Some(d) = drive_map.get(g.drive_id.as_str()) {
            if d.is_internal {
                internal_games_count += 1;
            } else {
                games_by_ext_drive.entry(d.id.clone()).or_default().push(g);
            }
        } else if g.drive_id == "internal" {
            internal_games_count += 1;
        } else {
            games_by_ext_drive.entry(g.drive_id.clone()).or_default().push(g);
        }
    }

    let mut required_drives: Vec<Drive> = games_by_ext_drive
        .keys()
        .filter_map(|did| drive_map.get(did.as_str()).map(|d| (*d).clone()))
        .collect();
    required_drives.sort_by(|a, b| a.bay_code.cmp(&b.bay_code));

    let mut suggestions = Vec::new();
    if required_drives.len() > 1 {
        // Check if any drive holds only 1 game that could potentially fit on another selected drive
        for (did, list) in &games_by_ext_drive {
            if list.len() == 1 {
                let solo = list[0];
                let d_name = drive_map.get(did.as_str()).map(|d| d.nickname.as_str()).unwrap_or(did);
                for other in &required_drives {
                    if other.id == *did {
                        continue;
                    }
                    let free = other.total_bytes.saturating_sub(other.used_bytes);
                    if other.total_bytes > 0 && free > solo.size_bytes + 5 * 1024 * 1024 * 1024 {
                        suggestions.push(format!(
                            "💡 Se você mover '{}' para '{}', pode deixar '{}' em casa!",
                            solo.title, other.nickname, d_name
                        ));
                        break;
                    }
                }
                if suggestions.is_empty() {
                    suggestions.push(format!(
                        "💡 '{}' está levando apenas '{}'. Vale checar se cabe no SSD interno ou em outro drive.",
                        d_name, solo.title
                    ));
                }
            }
        }
    } else if required_drives.len() == 1 {
        suggestions.push("🎉 Todos os jogos externos selecionados estão em 1 único SSD!".into());
    } else if internal_games_count > 0 {
        suggestions.push("✨ Todos os jogos escolhidos já estão no SSD interno — zero cabos na mochila!".into());
    }

    TripPlanResult {
        selected_games: id_set.len(),
        total_bytes,
        required_drives,
        internal_games_count,
        suggestions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_minimum_drives_for_trip() {
        let drives = vec![
            Drive { id: "internal".into(), is_internal: true, nickname: "Interno".into(), ..Default::default() },
            Drive { id: "d1".into(), bay_code: "BAY-01".into(), nickname: "NVMe".into(), total_bytes: 1000, used_bytes: 100, ..Default::default() },
            Drive { id: "d2".into(), bay_code: "BAY-02".into(), nickname: "SATA".into(), total_bytes: 1000, used_bytes: 200, ..Default::default() },
        ];
        let games = vec![
            Game { id: "g1".into(), title: "A".into(), drive_id: "internal".into(), size_bytes: 10, ..Default::default() },
            Game { id: "g2".into(), title: "B".into(), drive_id: "d1".into(), size_bytes: 20, ..Default::default() },
            Game { id: "g3".into(), title: "C".into(), drive_id: "d2".into(), size_bytes: 5, ..Default::default() },
        ];
        let plan = compute_trip_plan(&["g1".into(), "g2".into(), "g3".into()], &games, &drives);
        assert_eq!(plan.required_drives.len(), 2);
        assert_eq!(plan.internal_games_count, 1);
        assert_eq!(plan.total_bytes, 35);
        assert!(!plan.suggestions.is_empty());
    }
}
