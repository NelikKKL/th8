//! The part of GameManager that the enemy and bullet code needs.

/// Starting rank per difficulty (g_RankParams).
pub const g_RankParams: [i32; 6] = [10, 10, 8, 8, 16, 16];

#[derive(Default)]
pub struct GameManager {
    pub difficulty: i32,
    pub difficultyMask: u8,
    pub rank: i32,
    pub shotType: i32,
    pub score: i64,
}

impl GameManager {
    pub fn SetDifficulty(&mut self, difficulty: i32) {
        self.difficulty = difficulty.clamp(0, 4);
        self.difficultyMask = if self.difficulty < 4 { 1u8 << self.difficulty } else { 0xf };
        self.rank = g_RankParams[self.difficulty as usize];
    }

    pub fn IsWithinPlayfield(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        !(width / 2.0 + x < 0.0 || x - width / 2.0 > 384.0 || height / 2.0 + y < 0.0 || y - height / 2.0 > 448.0)
    }

    pub fn ScaleIntBasedOnRank(&self, upper: i32, lower: i32) -> i32 {
        self.rank.wrapping_mul(lower.wrapping_sub(upper)) / 32 + upper
    }

    pub fn ScaleFloatBasedOnRank(&self, upper: f32, lower: f32) -> f32 {
        upper + (self.rank as f32 * (lower - upper)) / 32.0
    }

    pub fn AddScore(&mut self, score: i32) {
        self.score += i64::from(score / 10);
    }
}
