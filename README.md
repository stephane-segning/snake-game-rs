# snake

A terminal Snake game written in Rust, with **no external dependencies**.

It runs in any terminal that has `stty` (Linux, macOS, WSL, and most Unix-like
systems). The board is sized to your terminal, the snake speeds up as it eats,
and the best score of the session is kept in the header.

## Run it

```sh
cargo run --release
```

The binary is `target/release/snake`. `snake --help` prints the usage.

## Controls

| Key | Action |
| --- | --- |
| `w` `a` `s` `d` or the arrow keys | turn the snake |
| `p` or space | pause and resume |
| `r` | restart |
| `q` or Ctrl-C | quit |

Eat the `*` to grow. Hitting a wall or your own body ends the game.

## How it is built

| File | What it holds |
| --- | --- |
| `src/game.rs` | The rules: the board, the snake, the food, collisions, scoring. Pure logic, no I/O. |
| `src/render.rs` | `frame()`: turns a game state into one frame of ANSI escape sequences. Pure, so it is tested. |
| `src/main.rs` | The terminal: raw mode through `stty`, the alternate screen, the keyboard thread, the game loop. |

Two details worth knowing:

- **No dependencies.** Random food placement uses a small xorshift generator,
  and the terminal is driven with ANSI escapes plus `stty`, so `cargo build`
  works offline and the build takes a second.
- **The terminal is always restored.** `Terminal` saves the `stty` state and
  puts it back on drop, so a crash or a panic does not leave your shell without
  echo. It also leaves the alternate screen and shows the cursor again.

## Tests

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

The tests cover the rules (wall and body collisions, growing, the vacated tail
cell, reversals, the win when the board is full, food placement) and the
rendering (the board, the HUD, the pause and game-over lines).
