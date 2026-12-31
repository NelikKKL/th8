//! Run state from GameManager: difficulty, rank, resources and the youkai gauge.

/// {rank, minRank, maxRank} per difficulty (g_RankParams).
pub const g_RankParams: [[i32; 3]; 6] = [[10, 8, 16], [10, 8, 16], [8, 8, 12], [8, 8, 12], [16, 15, 16], [16, 15, 16]];
pub const g_PointItemValues: [i32; 5] = [60000, 100000, 200000, 300000, 300000];
pub const g_TimeRequirementParams: [[i32; 4]; 9] = [
    [2000, 2500, 2700, 3000], [6500, 7200, 7200, 7200], [7500, 8500, 8800, 8800],
    [9999, 9999, 9999, 9999], [7500, 8500, 8500, 8500], [9999, 9999, 9999, 9999],
    [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0],
];
const g_PointItemExtendThresholds: [i32; 6] = [100, 250, 500, 800, 1100, 9999];
const g_ExPointItemExtendThresholds: [i32; 4] = [200, 666, 9999, 1];

pub const MAX_POWER: i32 = 128;

#[derive(Default)]
pub struct GameManager {
    pub difficulty: i32,
    pub difficultyMask: u8,
    pub rank: i32,
    pub minRank: i32,
    pub maxRank: i32,
    pub subRank: i32,
    pub shotType: i32,
    pub score: i64,
    pub livesRemaining: i32,
    pub bombsRemaining: i32,
    pub power: i32,
    pub graze: i32,
    pub grazeInStage: i32,
    pub pointItemsCollected: i32,
    pub pointItemsCollectedInStage: i32,
    pub pointItemExtendsSoFar: i32,
    pub nextPointItemExtendThreshold: i32,
    pub currentTimeOrbs: i32,
    pub totalTimeOrbs: i32,
    pub lastSpellTimeOrbThreshold: i32,
    pub pointItemValue: i32,
    pub youkaiGauge: i32,
    pub youkaiGaugeHumanLimit: i32,
    pub youkaiGaugeHumanEffectsThreshold: i32,
    pub youkaiGaugeHumanTintThreshold: i32,
    pub youkaiGaugeYoukaiLimit: i32,
    pub youkaiGaugeYoukaiEffectsThreshold: i32,
    pub youkaiGaugeYoukaiTintThreshold: i32,
    pub deaths: i32,
    pub gameplayFrameCounter: i32,
    /// Set by the boss scripts to stop bullets, timers and the player.
    pub scriptedUpdateFreeze: bool,
    /// 0 takes stage 6A after stage 5, 1 takes 6B.
    pub finalStageRoute: i32,
    /// showRetryMenu in the original: the last life is gone.
    pub gameOver: bool,
}

impl GameManager {
    pub fn SetDifficulty(&mut self, difficulty: i32) {
        self.difficulty = difficulty.clamp(0, 4);
        self.difficultyMask = if self.difficulty < 4 { 1u8 << self.difficulty } else { 0xf };
        let [rank, minRank, maxRank] = g_RankParams[self.difficulty as usize];
        self.rank = rank;
        self.minRank = minRank;
        self.maxRank = maxRank;
        self.pointItemValue = g_PointItemValues[self.difficulty as usize];
        self.livesRemaining = 2;
        self.UpdatePointItemExtendThreshold();
    }

    pub fn SetStage(&mut self, stage: usize) {
        self.lastSpellTimeOrbThreshold = g_TimeRequirementParams
            .get(stage)
            .and_then(|row| row.get(self.difficulty as usize))
            .copied()
            .unwrap_or(0);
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

    pub fn IncreaseSubrank(&mut self, amount: i32) {
        self.subRank += amount;
        while self.subRank >= 100 {
            self.rank += 1;
            self.subRank -= 100;
        }
        self.rank = self.rank.min(self.maxRank);
    }

    pub fn DecreaseSubrank(&mut self, amount: i32) {
        self.subRank -= amount;
        while self.subRank < 0 {
            self.rank -= 1;
            self.subRank += 100;
        }
        self.rank = self.rank.max(self.minRank);
    }

    pub fn AddPower(&mut self, amount: i32) {
        self.power = (self.power + amount).clamp(0, MAX_POWER);
    }

    pub fn SetPower(&mut self, power: i32) {
        self.power = power.clamp(0, MAX_POWER);
    }

    pub fn CollectExtend(&mut self) {
        if self.livesRemaining < 8 {
            self.livesRemaining += 1;
            self.IncreaseSubrank(200);
        } else if self.bombsRemaining < 8 {
            self.bombsRemaining += 1;
            self.IncreaseSubrank(200);
        }
    }

    pub fn UpdatePointItemExtendThreshold(&mut self) {
        let so_far = self.pointItemExtendsSoFar.max(0) as usize;
        self.nextPointItemExtendThreshold = if self.difficulty < 4 {
            match g_PointItemExtendThresholds.get(so_far) {
                Some(&threshold) => threshold,
                None => (self.pointItemExtendsSoFar - 5) * 500 + g_PointItemExtendThresholds[5],
            }
        } else if so_far < 3 {
            g_ExPointItemExtendThresholds[so_far]
        } else {
            99999
        };
    }

    pub fn AddTimeOrbs(&mut self, amount: i32) {
        if amount >= 0 || self.currentTimeOrbs >= -amount {
            self.currentTimeOrbs += amount;
            self.totalTimeOrbs += amount;
            if amount > 0 {
                let amount = amount + (self.totalTimeOrbs & 1);
                self.pointItemValue += 10 * (amount / 2);
            }
        } else {
            self.currentTimeOrbs = 0;
        }
    }

    pub fn AddToYoukaiGauge(&mut self, amount: i32) {
        self.youkaiGauge = (self.youkaiGauge + amount).clamp(
            self.youkaiGaugeHumanLimit.min(self.youkaiGaugeYoukaiLimit),
            self.youkaiGaugeYoukaiLimit.max(self.youkaiGaugeHumanLimit),
        );
    }

    pub fn GaugeIsExtremelyHuman(&self) -> bool {
        self.youkaiGauge <= self.youkaiGaugeHumanEffectsThreshold
    }
    pub fn GaugeIsModeratelyHuman(&self) -> bool {
        self.youkaiGauge <= self.youkaiGaugeHumanTintThreshold
    }
    pub fn GaugeIsExtremelyYoukai(&self) -> bool {
        self.youkaiGauge >= self.youkaiGaugeYoukaiEffectsThreshold
    }
    pub fn GaugeIsModeratelyYoukai(&self) -> bool {
        self.youkaiGauge >= self.youkaiGaugeYoukaiTintThreshold
    }
    pub fn IsSoloHuman(&self) -> bool {
        self.shotType >= 4 && self.shotType & 1 == 0
    }
    pub fn IsSoloYoukai(&self) -> bool {
        self.shotType >= 4 && self.shotType & 1 != 0
    }

    /// The gauge limits set in Player::AddedCallback.
    pub fn SetYoukaiGaugeLimits(&mut self) {
        let mut human = [-10000, -8000, -2000];
        let mut youkai = [10000, 8000, 2000];
        if self.shotType == 3 {
            human = [-5000, -3000, -2000];
        } else if self.shotType == 10 {
            human = [-5000, -3000, -2000];
            youkai = [5000, 3000, 2000];
        } else if self.IsSoloHuman() {
            youkai = [2000, 8000, 2001];
        } else if self.IsSoloYoukai() {
            human = [-2000, -8000, -2001];
        }
        [
            self.youkaiGaugeHumanLimit,
            self.youkaiGaugeHumanEffectsThreshold,
            self.youkaiGaugeHumanTintThreshold,
        ] = human;
        [
            self.youkaiGaugeYoukaiLimit,
            self.youkaiGaugeYoukaiEffectsThreshold,
            self.youkaiGaugeYoukaiTintThreshold,
        ] = youkai;
    }
}
