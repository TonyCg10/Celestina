//! Launcher grouping: a game's `<name> Launcher` and `bootstrapper-v2` become secondaries.

use crate::program::{Program, Secondary};

const LAUNCHER_SUFFIX: &str = " Launcher";
const BOOTSTRAPPER: &str = "bootstrapper-v2";

fn is_secondary_name(name: &str) -> bool {
    name.ends_with(LAUNCHER_SUFFIX) || name == BOOTSTRAPPER
}

/// Moves each launcher program under the program sharing its folder.
/// A launcher with no such program stays a program. Order of the rest is kept.
pub fn group_launchers(programs: &mut Vec<Program>) {
    let mut moves: Vec<(usize, usize)> = Vec::new();
    for (i, p) in programs.iter().enumerate() {
        if !is_secondary_name(&p.name) {
            continue;
        }
        let dir = p.working_dir();
        let host = programs
            .iter()
            .enumerate()
            .find(|(j, q)| *j != i && !is_secondary_name(&q.name) && q.working_dir() == dir);
        if let Some((j, _)) = host {
            moves.push((i, j));
        }
    }
    for &(i, j) in &moves {
        let sec = Secondary {
            name: programs[i].name.clone(),
            exe: programs[i].exe.clone(),
        };
        programs[j].secondary.push(sec);
    }
    let mut index = 0usize;
    programs.retain(|_| {
        let keep = !moves.iter().any(|&(i, _)| i == index);
        index += 1;
        keep
    });
}
