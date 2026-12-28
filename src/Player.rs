//! NOT a port of Player.cpp. A stand-in so that enemies and bullets have
//! something to aim at and collide with. Movement speeds, hitbox size and the
//! damage of the test shot are made up.

use crate::Float3::Float3;
use crate::ZunMath::{VectorAngle, ZUN_PI};

pub const INPUT_UP: u32 = 1;
pub const INPUT_DOWN: u32 = 2;
pub const INPUT_LEFT: u32 = 4;
pub const INPUT_RIGHT: u32 = 8;
pub const INPUT_SHOOT: u32 = 16;
pub const INPUT_FOCUS: u32 = 32;
pub const INPUT_CLEAR: u32 = 64;

const HIT_HALF_SIZE: f32 = 1.5;
const GRAZE_HALF_SIZE: f32 = 20.0;
const INVULNERABLE_FRAMES: u32 = 120;
pub const SHOT_DAMAGE: i32 = 8;

pub struct Player {
    pub position: Float3,
    pub focusMode: bool,
    pub shooting: bool,
    pub invulnerable: u32,
    pub hits: u32,
    pub grazes: u32,
}

impl Default for Player {
    fn default() -> Self {
        Player {
            position: Float3::new(192.0, 384.0, 0.0),
            focusMode: false,
            shooting: false,
            invulnerable: INVULNERABLE_FRAMES,
            hits: 0,
            grazes: 0,
        }
    }
}

impl Player {
    pub fn Update(&mut self, input: u32) {
        self.focusMode = input & INPUT_FOCUS != 0;
        self.shooting = input & INPUT_SHOOT != 0;
        let speed = if self.focusMode { 2.0 } else { 4.0 };
        let axis = |minus: u32, plus: u32| f32::from(u8::from(input & plus != 0)) - f32::from(u8::from(input & minus != 0));
        let mut x = axis(INPUT_LEFT, INPUT_RIGHT);
        let mut y = axis(INPUT_UP, INPUT_DOWN);
        if x != 0.0 && y != 0.0 {
            x *= std::f32::consts::FRAC_1_SQRT_2;
            y *= std::f32::consts::FRAC_1_SQRT_2;
        }
        self.Move(x * speed, y * speed);
        self.invulnerable = self.invulnerable.saturating_sub(1);
    }

    pub fn Move(&mut self, dx: f32, dy: f32) {
        self.position.x = (self.position.x + dx).clamp(8.0, 376.0);
        self.position.y = (self.position.y + dy).clamp(16.0, 432.0);
    }

    /// The human/youkai pair switches form with focus.
    pub fn IsYoukai(&self) -> bool {
        self.focusMode
    }

    pub fn AngleToPoint(&self, position: &Float3) -> f32 {
        let xDelta = self.position.x - position.x;
        let yDelta = self.position.y - position.y;
        if yDelta == 0.0 && xDelta == 0.0 {
            return ZUN_PI / 2.0;
        }
        VectorAngle(yDelta, xDelta)
    }

    fn Overlaps(&self, x: f32, y: f32, width: f32, height: f32, half: f32) -> bool {
        (self.position.x - x).abs() <= width / 2.0 + half && (self.position.y - y).abs() <= height / 2.0 + half
    }

    pub fn CheckGrazeCollision(&self, position: &Float3, size: &Float3) -> bool {
        self.Overlaps(position.x, position.y, size.x, size.y, GRAZE_HALF_SIZE)
    }

    /// Counts a hit and returns true if the box touches the hitbox.
    pub fn CheckBulletCollision(&mut self, position: &Float3, size: &Float3) -> bool {
        if self.invulnerable != 0 || !self.Overlaps(position.x, position.y, size.x, size.y, HIT_HALF_SIZE) {
            return false;
        }
        self.Hit();
        true
    }

    pub fn CalcLaserHitbox(&mut self, center: Float3, size: Float3, origin: Float3, angle: f32) {
        if self.invulnerable != 0 {
            return;
        }
        let (sine, cosine) = angle.sin_cos();
        let dx = self.position.x - origin.x;
        let dy = self.position.y - origin.y;
        let alongX = dx * cosine + dy * sine;
        let alongY = dy * cosine - dx * sine;
        if (alongX - (center.x - origin.x)).abs() <= size.x / 2.0 + HIT_HALF_SIZE
            && alongY.abs() <= size.y / 2.0 + HIT_HALF_SIZE
        {
            self.Hit();
        }
    }

    fn Hit(&mut self) {
        self.hits += 1;
        self.invulnerable = INVULNERABLE_FRAMES;
    }
}
