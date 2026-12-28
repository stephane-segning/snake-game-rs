//! Rendering: turns a game state into one frame of ANSI escape sequences.
//! It is a pure function of the state, so it is unit-tested too.

use crate::game::Game;

const RESET: &str = "\x1b[0m";
const BORDER: &str = "\x1b[36m";
const HEAD: &str = "\x1b[1;92m";
const BODY: &str = "\x1b[32m";
const FOOD: &str = "\x1b[1;91m";
const HUD: &str = "\x1b[1;97m";
const STATUS: &str = "\x1b[1;93m";

/// Everything a frame shows.
pub struct View<'a> {
    pub game: &'a Game,
    pub paused: bool,
    pub best: u32,
    /// A line shown under the board, such as the game-over text.
    pub message: Option<&'a str>,
}

const HINT: &str = "  w a s d / arrow keys: move    p: pause    q: quit";

/// Draw one frame, starting at the top-left corner of the screen.
pub fn frame(view: &View<'_>) -> String {
    let game = view.game;
    let w = game.width() as usize;
    let h = game.height() as usize;

    let mut out = String::with_capacity(w * h * 12 + 512);
    out.push_str("\x1b[H"); // cursor home

    // A flat lookup of what sits on each cell: 0 empty, 1 body, 2 head, 3 food.
    let mut cells = vec![0u8; w * h];
    for (i, p) in game.body().iter().enumerate() {
        cells[p.y as usize * w + p.x as usize] = if i == 0 { 2 } else { 1 };
    }
    let food = game.food();
    if (food.x as usize) < w && (food.y as usize) < h {
        cells[food.y as usize * w + food.x as usize] = 3;
    }

    // HUD.
    out.push_str(HUD);
    out.push_str(&format!(
        "  snake   score {:<4} best {:<4} length {:<3}",
        game.score(),
        view.best.max(game.score()),
        game.len()
    ));
    out.push_str(RESET);
    out.push_str("\r\n");

    // Top border.
    out.push_str(BORDER);
    out.push('┌');
    for _ in 0..w {
        out.push('─');
    }
    out.push('┐');
    out.push_str(RESET);
    out.push_str("\r\n");

    // Playfield.
    for y in 0..h {
        out.push_str(BORDER);
        out.push('│');
        out.push_str(RESET);
        for x in 0..w {
            match cells[y * w + x] {
                2 => {
                    out.push_str(HEAD);
                    out.push('@');
                    out.push_str(RESET);
                }
                1 => {
                    out.push_str(BODY);
                    out.push('o');
                    out.push_str(RESET);
                }
                3 => {
                    out.push_str(FOOD);
                    out.push('*');
                    out.push_str(RESET);
                }
                _ => out.push(' '),
            }
        }
        out.push_str(BORDER);
        out.push('│');
        out.push_str(RESET);
        out.push_str("\r\n");
    }

    // Bottom border.
    out.push_str(BORDER);
    out.push('└');
    for _ in 0..w {
        out.push('─');
    }
    out.push('┘');
    out.push_str(RESET);
    out.push_str("\r\n");

    // Status line, then clear everything below so a shorter line leaves no
    // leftovers from the frame before.
    out.push_str(STATUS);
    if let Some(message) = view.message {
        out.push_str(message);
    } else if view.paused {
        out.push_str("  paused — press p to resume");
    } else {
        out.push_str(HINT);
    }
    out.push_str(RESET);
    out.push_str("\x1b[K\x1b[J");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_has_the_board_the_hud_and_the_hint() {
        let game = Game::with_seed(10, 8, 3);
        let text = frame(&View {
            game: &game,
            paused: false,
            best: 0,
            message: None,
        });
        let plain = strip_ansi(&text);

        assert!(plain.contains("score 0"), "the HUD shows the score");
        assert!(plain.contains("length 3"), "the HUD shows the length");
        assert!(plain.contains(HINT), "the hint line is shown");
        // 1 HUD line + 1 top border + 8 rows + 1 bottom border + 1 status line.
        assert_eq!(plain.lines().count(), 12);
        assert_eq!(plain.lines().nth(1), Some("┌──────────┐"));
        assert_eq!(plain.lines().nth(10), Some("└──────────┘"));

        // Count the cells on the board rows only: the hint text has letters too.
        let board: String = plain.lines().skip(2).take(8).collect::<Vec<_>>().join("\n");
        assert_eq!(board.matches('@').count(), 1, "one head");
        assert_eq!(board.matches('o').count(), 2, "two body cells");
        assert_eq!(board.matches('*').count(), 1, "one food");
        assert_eq!(board.matches(' ').count(), 80 - 4, "the rest is empty");
    }

    #[test]
    fn a_paused_game_says_so() {
        let game = Game::with_seed(10, 6, 3);
        let text = strip_ansi(&frame(&View {
            game: &game,
            paused: true,
            best: 0,
            message: None,
        }));
        assert!(text.contains("paused"));
    }

    #[test]
    fn a_message_replaces_the_hint_and_the_best_score_is_shown() {
        let game = Game::with_seed(10, 6, 3);
        let text = strip_ansi(&frame(&View {
            game: &game,
            paused: false,
            best: 30,
            message: Some("  game over — score 0."),
        }));
        assert!(text.contains("game over — score 0."));
        assert!(text.contains("best 30"));
        assert!(!text.contains(HINT));
    }

    fn strip_ansi(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // Skip until the final byte of the escape sequence.
                for e in chars.by_ref() {
                    if e.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }
}
