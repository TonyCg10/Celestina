//! niri IPC for the mirror window's size: the tile the window lands in and
//! the size that shows the whole phone picture at its aspect.

/// The gap niri keeps around a tile, in logical pixels, as the author's
/// configuration sets it.
pub const NIRI_GAP: i32 = 12;

fn json(what: &str) -> Option<serde_json::Value> {
    let mut command = std::process::Command::new("niri");
    command
        .args(["msg", "--json", what])
        .stderr(std::process::Stdio::null());
    // A process the daemon launched may lack the socket variable; the
    // socket sits in the runtime dir under the display's name.
    if std::env::var_os("NIRI_SOCKET").is_none() {
        if let Some(socket) = socket() {
            command.env("NIRI_SOCKET", socket);
        }
    }
    let out = output_within(command, IPC_LIMIT)?;
    let value: serde_json::Value = serde_json::from_slice(&out).ok()?;
    Some(value)
}

/// niri's IPC socket for this session's display, found in the runtime dir.
fn socket() -> Option<std::path::PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from)?;
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-1".into());
    let prefix = format!("niri.{display}.");
    std::fs::read_dir(runtime)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".sock"))
        })
}

/// Where a mirror window lives, or will: the output's logical size and the
/// height of the tiles on its workspace, so a window can be sized to the
/// tile before it shows and refitted when it turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    /// The window's id, when it already exists.
    pub id: Option<u64>,
    pub output_width: i32,
    pub output_height: i32,
    /// The tallest tiled window on the workspace, the height a new tile
    /// gets; the window's own height when it is alone.
    pub tile_height: i32,
}

/// How long one `niri msg` may take: a hung socket must not hold the
/// window's exit, which joins the thread that asks.
const IPC_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// `command`'s standard output, or none when it fails or outlives `limit`
/// (it is killed then).
fn output_within(
    mut command: std::process::Command,
    limit: std::time::Duration,
) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut child = command.stdout(std::process::Stdio::piped()).spawn().ok()?;
    // Read on a thread of its own: a reply larger than the pipe would block
    // the child until it is read.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).ok().map(|_| out)
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
    reader.join().ok().flatten()
}

/// The tile of this process's mirror window (its title starts with
/// `title`) if it is mapped, else the tile a new window would get on the
/// focused workspace.
pub fn tile(pid: u32, title: &str) -> Option<Tile> {
    let windows = json("windows")?;
    let workspaces = json("workspaces")?;
    let outputs = json("outputs")?;
    let list = windows.as_array()?;
    let mine = list.iter().find(|w| {
        w["pid"].as_u64() == Some(u64::from(pid))
            && w["title"].as_str().is_some_and(|t| t.starts_with(title))
    });
    let workspace_id = match mine {
        Some(w) => w["workspace_id"].as_u64()?,
        None => workspaces
            .as_array()?
            .iter()
            .find(|ws| ws["is_focused"].as_bool() == Some(true))?["id"]
            .as_u64()?,
    };
    let output_name = workspaces
        .as_array()?
        .iter()
        .find(|ws| ws["id"].as_u64() == Some(workspace_id))?["output"]
        .as_str()?
        .to_owned();
    let logical = &outputs[&output_name]["logical"];
    let output_width = logical["width"].as_i64()? as i32;
    let output_height = logical["height"].as_i64()? as i32;
    let tallest = list
        .iter()
        .filter(|w| {
            w["workspace_id"].as_u64() == Some(workspace_id)
                && w["is_floating"].as_bool() != Some(true)
        })
        .filter_map(|w| w["layout"]["window_size"][1].as_i64())
        .max()
        .map(|h| h as i32);
    Some(Tile {
        id: mine.and_then(|w| w["id"].as_u64()),
        output_width,
        output_height,
        tile_height: tallest.unwrap_or(output_height - 2 * NIRI_GAP),
    })
}

/// The window size that shows the whole picture at its aspect inside the
/// tile: the tile's height with the width that follows, unless that is
/// wider than the output, in which case the output's width with the
/// height that follows.
pub fn fitted_size(tile: &Tile, picture_width: i32, picture_height: i32) -> (i32, i32) {
    if picture_width <= 0 || picture_height <= 0 {
        return (tile.tile_height, tile.tile_height);
    }
    let aspect = f64::from(picture_width) / f64::from(picture_height);
    let max_width = tile.output_width - 2 * NIRI_GAP;
    let width = (f64::from(tile.tile_height) * aspect).round() as i32;
    if width <= max_width {
        (width, tile.tile_height)
    } else {
        (max_width, (f64::from(max_width) / aspect).round() as i32)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_fit_takes_the_tile_height_or_the_output_width() {
        let tile = super::Tile {
            id: Some(1),
            output_width: 1920,
            output_height: 1080,
            tile_height: 1010,
        };
        assert_eq!(super::fitted_size(&tile, 664, 1440), (466, 1010));
        assert_eq!(super::fitted_size(&tile, 1440, 664), (1896, 874));
    }
}
