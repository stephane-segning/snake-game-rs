//! Pure Snake logic: no terminal, no I/O, so every rule is unit-tested.

use std::collections::VecDeque;

/// A cell of the playfield. `(0, 0)` is the top-left corner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Point { x, y }
    }
}

/// Direction of travel of the snake's head.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub const fn delta(self) -> Point {
        match self {
            Direction::Up => Point::new(0, -1),
            Direction::Down => Point::new(0, 1),
            Direction::Left => Point::new(-1, 0),
            Direction::Right => Point::new(1, 0),
        }
    }

    pub const fn opposite(self) -> Direction {
        match self {
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
        }
    }
}

/// What one tick of the game did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The snake moved one cell.
    Moved,
    /// The snake moved one cell and ate the food.
    Ate,
    /// The snake hit a wall or itself; the head did not move.
    Died,
    /// The snake ate the last free cell: the board is full.
    Won,
}

/// Tiny xorshift64 generator, so the game needs no dependencies.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // Zero is a fixed point of xorshift, so never start from it.
        Rng(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// The whole game state of one playthrough.
pub struct Game {
    width: i32,
    height: i32,
    /// Head first, tail last. Never empty.
    body: VecDeque<Point>,
    direction: Direction,
    /// A turn asked for since the last tick; applied on the next tick.
    pending: Option<Direction>,
    food: Point,
    score: u32,
    rng: Rng,
}

impl Game {
    /// Start a game on a `width` x `height` playfield, seeded from the clock.
    pub fn new(width: i32, height: i32) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        Self::with_seed(width, height, seed)
    }

    /// Start a game with a fixed seed, so a playthrough is reproducible.
    pub fn with_seed(width: i32, height: i32, seed: u64) -> Self {
        let width = width.max(8);
        let height = height.max(8);
        let cx = width / 2;
        let cy = height / 2;
        let mut body = VecDeque::new();
        body.push_back(Point::new(cx, cy));
        body.push_back(Point::new(cx - 1, cy));
        body.push_back(Point::new(cx - 2, cy));

        let mut game = Game {
            width,
            height,
            body,
            direction: Direction::Right,
            pending: None,
            food: Point::new(0, 0),
            score: 0,
            rng: Rng::new(seed),
        };
        game.place_food();
        game
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    /// Head first, tail last.
    pub fn body(&self) -> &VecDeque<Point> {
        &self.body
    }

    pub fn head(&self) -> Point {
        *self.body.front().expect("the snake always has a head")
    }

    pub fn food(&self) -> Point {
        self.food
    }

    pub fn score(&self) -> u32 {
        self.score
    }

    pub fn len(&self) -> usize {
        self.body.len()
    }

    /// The direction the head will travel on the next tick. The tests use it
    /// to check that a turn is queued or refused; the game loop does not.
    #[cfg(test)]
    pub fn direction(&self) -> Direction {
        self.pending.unwrap_or(self.direction)
    }

    /// Ask the snake to turn. A turn that would reverse the direction the
    /// snake is travelling in is ignored, and a turn replaces a turn that is
    /// already queued, so two fast presses cannot fold the snake into itself.
    pub fn set_direction(&mut self, dir: Direction) {
        if dir != self.direction && dir != self.direction.opposite() {
            self.pending = Some(dir);
        }
    }

    /// Advance the game by one step.
    pub fn tick(&mut self) -> Outcome {
        let dir = self.pending.take().unwrap_or(self.direction);
        self.direction = dir;

        let head = self.head();
        let delta = dir.delta();
        let next = Point::new(head.x + delta.x, head.y + delta.y);

        if next.x < 0 || next.y < 0 || next.x >= self.width || next.y >= self.height {
            return Outcome::Died;
        }

        let eats = next == self.food;
        // The tail leaves its cell on the same tick, unless the snake grows.
        let tail = self.body.back().copied();
        let tail_leaves = tail == Some(next) && !eats;
        let hits_self = self.body.iter().any(|&p| p == next) && !tail_leaves;
        if hits_self {
            return Outcome::Died;
        }

        self.body.push_front(next);

        if eats {
            self.score += 1;
            if self.body.len() as i32 >= self.width * self.height {
                return Outcome::Won;
            }
            self.place_food();
            Outcome::Ate
        } else {
            self.body.pop_back();
            Outcome::Moved
        }
    }

    /// Put the food on a free cell chosen at random. Leaves the food where it
    /// is when the board is full; `tick` reports `Won` in that case.
    fn place_food(&mut self) {
        let mut free = Vec::with_capacity((self.width * self.height) as usize);
        for y in 0..self.height {
            for x in 0..self.width {
                let p = Point::new(x, y);
                if !self.body.contains(&p) {
                    free.push(p);
                }
            }
        }
        if free.is_empty() {
            return;
        }
        let idx = self.rng.below(free.len() as u64) as usize;
        self.food = free[idx];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::with_seed(20, 12, 42)
    }

    #[test]
    fn starts_centered_heading_right() {
        let g = game();
        assert_eq!(g.len(), 3);
        assert_eq!(g.head(), Point::new(10, 6));
        assert_eq!(g.direction(), Direction::Right);
        assert_eq!(g.score(), 0);
    }

    #[test]
    fn food_is_never_placed_on_the_snake() {
        // A 20-cell snake across the middle of an 8x8 board would not fit, so
        // use a roomy board and a snake that covers most of one row.
        let mut body = VecDeque::new();
        for x in (0..20).rev() {
            body.push_back(Point::new(x, 6));
        }
        let mut g = Game {
            width: 20,
            height: 12,
            body,
            direction: Direction::Right,
            pending: None,
            food: Point::new(0, 0),
            score: 0,
            rng: Rng::new(99),
        };

        let mut seen = std::collections::HashSet::new();
        for _ in 0..500 {
            g.place_food();
            let f = g.food();
            assert!(!g.body().contains(&f), "food landed on the snake at {f:?}");
            assert!(
                f.x >= 0 && f.x < 20 && f.y >= 0 && f.y < 12,
                "food left the board at {f:?}"
            );
            seen.insert(f);
        }
        assert!(seen.len() > 50, "the food should move around, saw {seen:?}");
    }

    #[test]
    fn the_food_moves_after_it_is_eaten() {
        let mut g = game();
        let head = g.head();
        g.food = Point::new(head.x + 1, head.y);
        let eaten = g.food();
        assert_eq!(g.tick(), Outcome::Ate);
        assert_ne!(g.food(), eaten, "a new food is placed after eating");
        assert!(!g.body().contains(&g.food()));
    }

    #[test]
    fn moves_one_cell_per_tick_and_keeps_its_length() {
        let mut g = game();
        let head = g.head();
        assert_eq!(g.tick(), Outcome::Moved);
        assert_eq!(g.head(), Point::new(head.x + 1, head.y));
        assert_eq!(g.len(), 3);
    }

    #[test]
    fn eating_grows_the_snake_and_scores() {
        let mut g = game();
        let head = g.head();
        g.food = Point::new(head.x + 1, head.y);
        assert_eq!(g.tick(), Outcome::Ate);
        assert_eq!(g.score(), 1);
        assert_eq!(g.len(), 4);
        assert_eq!(g.head(), Point::new(head.x + 1, head.y));
    }

    #[test]
    fn a_wall_ends_the_game_without_moving() {
        let mut g = Game::with_seed(8, 8, 7);
        g.food = Point::new(0, 0); // keep the food out of the way
        let mut last = Outcome::Moved;
        let mut steps = 0;
        while last != Outcome::Died {
            last = g.tick();
            steps += 1;
            assert!(steps < 50, "the snake never reached the wall");
        }
        assert_eq!(g.head(), Point::new(7, 4));
        assert_eq!(g.score(), 0);
    }

    #[test]
    fn a_reversal_is_ignored() {
        let mut g = game();
        g.set_direction(Direction::Left);
        assert_eq!(g.direction(), Direction::Right);
        assert_eq!(g.tick(), Outcome::Moved);
        assert_eq!(g.head(), Point::new(11, 6));
    }

    #[test]
    fn a_queued_turn_cannot_be_folded_back_into_the_snake() {
        let mut g = game();
        g.set_direction(Direction::Up);
        // A second press before the tick must not turn the snake again:
        // left is the reverse of the rightward travel, so it is refused.
        g.set_direction(Direction::Left);
        assert_eq!(g.direction(), Direction::Up);
        g.tick();
        assert_eq!(g.head(), Point::new(10, 5));
        // The next tick moves on in the same direction, not left.
        g.tick();
        assert_eq!(g.head(), Point::new(10, 4));
    }

    #[test]
    fn a_turn_can_be_changed_before_the_tick() {
        let mut g = game();
        g.set_direction(Direction::Up);
        // Down is the reverse of the queued turn but not of the travel, and
        // the snake is still heading right, so it is a legal turn.
        g.set_direction(Direction::Down);
        assert_eq!(g.direction(), Direction::Down);
        g.tick();
        assert_eq!(g.head(), Point::new(10, 7));
    }

    #[test]
    fn the_same_direction_twice_is_harmless() {
        let mut g = game();
        g.set_direction(Direction::Right);
        g.set_direction(Direction::Right);
        assert_eq!(g.tick(), Outcome::Moved);
        assert_eq!(g.head(), Point::new(11, 6));
    }

    #[test]
    fn moving_into_the_vacated_tail_cell_is_allowed() {
        // A four-cell ring: head at (2,1), tail at (3,1) right next to it.
        let mut g = Game {
            width: 8,
            height: 8,
            body: VecDeque::from([
                Point::new(2, 1),
                Point::new(2, 2),
                Point::new(3, 2),
                Point::new(3, 1),
            ]),
            direction: Direction::Right,
            pending: None,
            food: Point::new(7, 7),
            score: 0,
            rng: Rng::new(1),
        };
        assert_eq!(g.tick(), Outcome::Moved);
        assert_eq!(g.head(), Point::new(3, 1));
        assert_eq!(g.len(), 4);
    }

    #[test]
    fn growing_into_the_tail_cell_is_a_collision() {
        let mut g = Game {
            width: 8,
            height: 8,
            body: VecDeque::from([
                Point::new(2, 1),
                Point::new(2, 2),
                Point::new(3, 2),
                Point::new(3, 1),
            ]),
            direction: Direction::Right,
            pending: None,
            food: Point::new(3, 1),
            score: 0,
            rng: Rng::new(1),
        };
        assert_eq!(g.tick(), Outcome::Died);
        assert_eq!(g.head(), Point::new(2, 1));
    }

    #[test]
    fn running_into_the_body_is_a_collision() {
        // Head at (3,3) heading down into (3,4), which is body but not the tail.
        let mut g = Game {
            width: 8,
            height: 8,
            body: VecDeque::from([
                Point::new(3, 3),
                Point::new(4, 3),
                Point::new(4, 4),
                Point::new(3, 4),
                Point::new(2, 4),
                Point::new(2, 3),
            ]),
            direction: Direction::Down,
            pending: None,
            food: Point::new(7, 7),
            score: 0,
            rng: Rng::new(1),
        };
        assert_eq!(g.tick(), Outcome::Died);
        assert_eq!(g.head(), Point::new(3, 3));
    }

    #[test]
    fn filling_the_board_wins() {
        // An 8x8 board covered by one boustrophedon snake path, head at the
        // second-to-last cell of the path, the food on the last one.
        let mut path = Vec::new();
        for y in 0..8 {
            let row: Vec<Point> = if y % 2 == 0 {
                (0..8).map(|x| Point::new(x, y)).collect()
            } else {
                (0..8).rev().map(|x| Point::new(x, y)).collect()
            };
            path.extend(row);
        }
        let food = *path.last().expect("the path is not empty");
        let mut body = VecDeque::new();
        for p in path[..path.len() - 1].iter().rev() {
            body.push_back(*p);
        }
        let head = *body.front().expect("the snake is not empty");
        assert_eq!(body.len(), 63);
        assert_eq!(head, Point::new(1, 7));
        assert_eq!(food, Point::new(0, 7));

        let mut g = Game {
            width: 8,
            height: 8,
            body,
            direction: Direction::Left,
            pending: None,
            food,
            score: 62,
            rng: Rng::new(1),
        };
        assert_eq!(g.tick(), Outcome::Won);
        assert_eq!(g.len(), 64);
        assert_eq!(g.score(), 63);
    }

    #[test]
    fn a_seeded_game_is_reproducible() {
        let a = Game::with_seed(20, 12, 1234);
        let b = Game::with_seed(20, 12, 1234);
        assert_eq!(a.food(), b.food());
        assert_eq!(a.body(), b.body());
    }
}
