//! Terminal Snake: a small game that runs in the terminal, written in Rust
//! with no external dependencies.

mod game;
mod render;

use std::io::{self, IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use game::{Direction, Game, Outcome};
use render::View;

const HELP: &str = "\
snake — a terminal Snake game

USAGE:
    snake            play the game
    snake --help     show this text

CONTROLS:
    w a s d / arrow keys   turn
    p or space             pause
    r                      restart
    q or Ctrl-C            quit

The board is sized to your terminal, and the snake speeds up as it eats.
";

fn main() {
    if let Err(err) = run() {
        eprintln!("snake: {err}");
        std::process::exit(1);
    }
}

fn run() -> io::Result<()> {
    if std::env::args().skip(1).any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }

    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!(
            "snake: this game needs an interactive terminal.\n\
             Run it directly in a terminal window (or through `script` / a tmux pane)."
        );
        std::process::exit(2);
    }

    let (rows, cols) = terminal_size();
    if rows < 12 || cols < 20 {
        eprintln!("snake: the terminal is too small ({cols}x{rows}); it needs at least 20x12.");
        std::process::exit(2);
    }

    // Leave one row for the HUD, two for the borders and one for the status
    // line, and keep the board at a comfortable size on a big terminal.
    let width = (cols - 4).clamp(10, 60);
    let height = (rows - 6).clamp(8, 24);

    let mut terminal = Terminal::enter()?;
    let keys = spawn_input();
    let mut best = 0;
    let result = play(&keys, width, height, &mut best);
    terminal.restore();
    result
}

/// The game loop: draw, wait for a key or for the tick, repeat.
fn play(keys: &Receiver<Key>, width: i32, height: i32, best: &mut u32) -> io::Result<()> {
    let mut out = io::stdout();
    let mut game = Game::new(width, height);
    let mut paused = false;
    let mut over: Option<Outcome> = None;

    loop {
        let message = match over {
            Some(Outcome::Died) => Some(format!(
                "  game over — score {}.  r: play again    q: quit",
                game.score()
            )),
            Some(Outcome::Won) => Some(format!(
                "  board filled — score {}.  r: play again    q: quit",
                game.score()
            )),
            _ => None,
        };

        let frame = render::frame(&View {
            game: &game,
            paused,
            best: *best,
            message: message.as_deref(),
        });
        out.write_all(frame.as_bytes())?;
        out.flush()?;

        // After the game ends, only restart and quit make sense.
        if over.is_some() {
            match keys.recv() {
                Ok(Key::Quit) | Err(_) => break,
                Ok(Key::Restart) | Ok(Key::Pause) => {
                    game = Game::new(width, height);
                    over = None;
                    paused = false;
                }
                Ok(_) => {}
            }
            continue;
        }

        // While paused, wait for a key without ticking the game.
        let wait = if paused {
            Duration::from_secs(3600)
        } else {
            Duration::from_millis(tick_ms(game.score()))
        };

        match keys.recv_timeout(wait) {
            Ok(Key::Quit) => break,
            Ok(Key::Pause) => paused = !paused,
            Ok(Key::Restart) => {
                game = Game::new(width, height);
                paused = false;
            }
            Ok(Key::Up) if !paused => game.set_direction(Direction::Up),
            Ok(Key::Down) if !paused => game.set_direction(Direction::Down),
            Ok(Key::Left) if !paused => game.set_direction(Direction::Left),
            Ok(Key::Right) if !paused => game.set_direction(Direction::Right),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                if !paused {
                    match game.tick() {
                        Outcome::Moved | Outcome::Ate => {}
                        finished => {
                            *best = (*best).max(game.score());
                            over = Some(finished);
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    *best = (*best).max(game.score());
    Ok(())
}

/// Milliseconds between two ticks: the snake gets faster as the score grows.
fn tick_ms(score: u32) -> u64 {
    let ms = 140 - score as i64 * 4;
    ms.clamp(55, 200) as u64
}

/// A key the game understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Up,
    Down,
    Left,
    Right,
    Pause,
    Restart,
    Quit,
}

/// Read the keyboard on a thread of its own and send the keys over a channel.
fn spawn_input() -> Receiver<Key> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut stdin = stdin.lock();
        let mut buf = [0u8; 1];

        loop {
            match stdin.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Key::Quit);
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }

            let key = match buf[0] {
                b'\x1b' => {
                    // An escape sequence: ESC [ A/B/C/D for the arrow keys.
                    let mut seq = [0u8; 2];
                    if stdin.read_exact(&mut seq).is_err() {
                        break;
                    }
                    match seq {
                        [b'[', b'A'] => Key::Up,
                        [b'[', b'B'] => Key::Down,
                        [b'[', b'C'] => Key::Right,
                        [b'[', b'D'] => Key::Left,
                        _ => continue,
                    }
                }
                b'w' | b'W' | b'k' => Key::Up,
                b's' | b'S' | b'j' => Key::Down,
                b'a' | b'A' | b'h' => Key::Left,
                b'd' | b'D' | b'l' => Key::Right,
                b'p' | b'P' | b' ' => Key::Pause,
                b'r' | b'R' => Key::Restart,
                b'q' | b'Q' | 0x03 => Key::Quit,
                _ => continue,
            };

            if tx.send(key).is_err() {
                break;
            }
        }
    });
    rx
}

/// The terminal in raw-ish mode on the alternate screen, restored on drop.
struct Terminal {
    saved: Option<String>,
}

impl Terminal {
    fn enter() -> io::Result<Terminal> {
        let saved = stty(&["-g"])?.trim().to_string();
        stty(&["-echo", "-icanon", "min", "1", "time", "0"])?;
        let mut out = io::stdout();
        out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[2J")?;
        out.flush()?;
        Ok(Terminal { saved: Some(saved) })
    }

    fn restore(&mut self) {
        if let Some(saved) = self.saved.take() {
            let _ = stty(&[saved.as_str()]);
        }
        let mut out = io::stdout();
        let _ = out.write_all(b"\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = out.flush();
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Run `stty` against the terminal on stdin and return its output.
fn stty(args: &[&str]) -> io::Result<String> {
    let output = Command::new("stty")
        .args(args)
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "`stty {}` failed; is stdin a terminal?",
            args.join(" ")
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The terminal size as (rows, cols), falling back to 24x80.
fn terminal_size() -> (i32, i32) {
    if let Ok(text) = stty(&["size"]) {
        let mut parts = text.split_whitespace();
        if let (Some(rows), Some(cols)) = (parts.next(), parts.next()) {
            if let (Ok(rows), Ok(cols)) = (rows.parse::<i32>(), cols.parse::<i32>()) {
                if rows > 0 && cols > 0 {
                    return (rows, cols);
                }
            }
        }
    }
    (24, 80)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snake_speeds_up_but_never_stops() {
        assert_eq!(tick_ms(0), 140);
        assert!(tick_ms(10) < tick_ms(0), "a higher score must tick faster");
        assert!(tick_ms(1_000) >= 55, "the tick must stay playable");
        assert!(tick_ms(0) <= 200);
    }
}
