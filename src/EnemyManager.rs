//! Enemy storage, spawning, movement and phase changes (EnemyManager.cpp).
//! Enemy pointers are slot numbers. While an enemy is being updated it is taken
//! out of its slot, so the other slots can be changed freely.
//! Not ported: items, effects, sounds, boss markers, trails.

use crate::th08::Globals;
use crate::AnmManager::AnmVm;
use crate::BulletManager::BulletSpawnDescriptor;
use crate::EclManager::{EclManager, EnemyEclContext, MAX_ECL_CALL_DEPTH};
use crate::EnemyTimeline::EclTimeline;
use crate::Float3::{Float2, Float3};
use crate::GameManager::MAX_POWER;
use crate::ItemManager::{ITEM_POINT, ITEM_POWER_SMALL, ITEM_STATE_DEFAULT};
use crate::Supervisor::{framerateMultiplier, ZunTimer};
use crate::ZunColor::ZunColor;
use crate::ZunMath::VectorAngle;
use crate::Global::AddNormalizeAngle;

pub const MAX_ENEMIES: usize = 480;
const MAX_SPAWN_DEPTH: u32 = 12;

/// Power (0) or point (1) item for enemies with drop type -1.
pub const g_EnemyDropSchedule: [u8; 32] = [
    0, 0, 1, 0, 1, 0, 0, 0,
    1, 1, 0, 0, 1, 1, 1, 0,
    1, 0, 1, 0, 1, 0, 1, 0,
    1, 0, 0, 1, 1, 1, 0, 0,
];

pub const ENEMY_MOVEMENT_MODE_NONE: u8 = 0;
pub const ENEMY_MOVEMENT_MODE_POLAR: u8 = 1;
pub const ENEMY_MOVEMENT_MODE_INTERPOLATED: u8 = 2;
pub const ENEMY_MOVEMENT_MODE_ORBIT: u8 = 3;

pub const ENEMY_ANM_DIRECTION_IDLE: u8 = 0;
pub const ENEMY_ANM_DIRECTION_LEFT: u8 = 1;
pub const ENEMY_ANM_DIRECTION_RIGHT: u8 = 2;
pub const ENEMY_ANM_DIRECTION_UNINITIALIZED: u8 = 0xff;

#[derive(Clone, Copy, Default)]
pub struct EnemyAnmScripts {
    pub idleInitial: i16,
    pub idleFromLeft: i16,
    pub idleFromRight: i16,
    pub moveLeft: i16,
    pub moveRight: i16,
    pub special: i16,
}

#[derive(Clone, Copy, Default)]
pub struct EnemyBulletRankInfluence {
    pub speedLow: f32,
    pub speedHigh: f32,
    pub count1Low: i16,
    pub count1High: i16,
    pub count2Low: i16,
    pub count2High: i16,
}

#[derive(Clone, Copy, Default)]
pub struct EnemyMovementBounds {
    pub lower: Float2,
    pub upper: Float2,
}

#[derive(Clone, Default)]
pub struct EnemyChildEclBlock {
    pub subId: i32,
    pub callStackDepth: i16,
    pub eclContext: EnemyEclContext,
    pub callStack: Vec<EnemyEclContext>,
}

/// The bit fields of flags1/flags2 are plain fields here.
#[derive(Clone, Default)]
pub struct Enemy {
    pub vm: AnmVm,
    pub secondaryVms: [AnmVm; 2],
    pub activeEclContext: EnemyEclContext,
    pub activeEclCallStack: Vec<EnemyEclContext>,
    pub eclIntVariables: [i32; 8],
    pub eclFloatVariables: [f32; 8],
    pub mainEclCallStackDepth: i16,
    pub activeEclCallStackDepth: i16,
    pub deathCallbackSubId: i16,
    pub eclSubroutineIds: [i16; 32],
    pub pendingEclSubroutineIndex: i16,
    pub position: Float3,
    pub positionOffset: Float3,
    pub velocity: Float3,
    pub previousPosition: Float3,
    pub lastFrameDisplacement: Float3,
    pub hitboxDimensions: Float3,
    pub secondaryHitboxDimensions: Float3,
    pub worldPosition: Float3,
    pub movementAngle: f32,
    pub angularVelocity: f32,
    pub orbitAngle: f32,
    pub orbitAngularVelocity: f32,
    pub parentEnemy: Option<usize>,
    pub speed: f32,
    pub acceleration: f32,
    pub orbitRadius: f32,
    pub radialVelocity: f32,
    pub shootOffset: Float3,
    pub movementInterpolationDelta: Float3,
    pub movementInterpolationOrigin: Float3,
    pub movementTimer: ZunTimer,
    pub movementDuration: i32,
    pub bulletRankInfluence: EnemyBulletRankInfluence,
    pub life: i32,
    pub maxLife: i32,
    pub phaseStartingLife: i32,
    pub score: i32,
    pub enemyIndex: usize,
    pub bossTimer: ZunTimer,
    pub displayColor: ZunColor,
    pub bulletSpawnDescriptor: BulletSpawnDescriptor,
    /// Offset of the deferred shot instruction.
    pub pendingShotInstruction: Option<usize>,
    pub shootIntervalFrames: i32,
    pub shootIntervalTimer: ZunTimer,
    pub laserSpawnDescriptor: BulletSpawnDescriptor,
    pub laserSlots: [Option<usize>; 32],
    pub selectedLaserSlot: i32,
    pub itemDropType: i32,
    pub deathAnm1: i8,
    pub deathAnm2: u8,
    pub deathAnm3: u8,
    pub bossSlot: u8,
    pub damageFlashTimer: u8,
    pub anmDirection: u8,
    pub drawGroup: u8,
    pub eclDifficultyMaskOverride: u8,
    pub anmScripts: EnemyAnmScripts,
    pub movementBounds: EnemyMovementBounds,
    pub minimumPlayerDistanceSquared: f32,
    pub lastDamage: i32,
    pub lifeCallbackThresholds: [i32; 4],
    pub lifeCallbackSubIds: [i32; 4],
    pub timerCallbackThresholdFrames: i32,
    pub timerCallbackSubId: i32,
    pub linkedChildCount: i32,
    pub childEclBlocks: [Option<Box<EnemyChildEclBlock>>; 4],
    /// Set when opcode 135 replaces the child context that is running.
    pub releasedChildContext: bool,
    pub damageReductionTimer: i32,
    pub playerShotHitAccumulator: i32,
    pub powerOrPointItemDropCount: i32,
    pub pointItemDropCount: i32,
    /// Position in the parent's attachment chain.
    pub attachSequence: u32,

    pub active: bool,
    pub boss: bool,
    pub collision: bool,
    pub damageable: bool,
    pub noSprite: bool,
    pub hidePrimaryAnm: bool,
    pub acceptsDamage: bool,
    pub specialInteraction: bool,
    pub linkedChild: bool,
    pub inheritParentPosition: bool,
    pub suppressDeathEffects: bool,
    pub youkaiAligned: bool,
    pub movementMode: u8,
    pub movementEasing: u8,
    pub deferBulletPattern: bool,
    pub mirrorMovementX: bool,
    pub clampPosition: bool,
    pub deathMode: u8,
    pub persistAfterDeath: bool,
    pub hasBeenInBounds: bool,
    pub rotateAnmWithMovement: bool,
    pub disableEclCallStack: bool,
    pub timeoutSpell: bool,
    pub allowOffscreen: bool,
    pub pauseTimer: bool,
    pub noDamageDuringStop: bool,
    pub alternateAnmBank: bool,
    pub deathLatch: bool,
    pub noDeath: bool,
    pub forcePause: bool,
    pub extraVmFixedOffset: bool,
}

impl Enemy {
    /// The spawn template set up by EnemyManager::Initialize.
    pub fn new() -> Enemy {
        let mut enemy = Enemy::default();
        enemy.activeEclCallStack = vec![EnemyEclContext::default(); MAX_ECL_CALL_DEPTH];
        for vm in &mut enemy.secondaryVms {
            vm.scriptIndex = -1;
        }
        enemy.active = true;
        enemy.hitboxDimensions = Float3::new(24.0, 24.0, 24.0);
        enemy.life = 1;
        enemy.score = 100;
        enemy.anmScripts.moveLeft = -1;
        enemy.anmScripts.moveRight = -1;
        enemy.anmScripts.idleInitial = -1;
        enemy.collision = true;
        enemy.damageable = true;
        enemy.acceptsDamage = true;
        enemy.deathCallbackSubId = -1;
        enemy.pendingEclSubroutineIndex = -1;
        enemy.lifeCallbackThresholds = [-1; 4];
        enemy.timerCallbackThresholdFrames = -1;
        enemy.bulletRankInfluence.speedLow = -0.15;
        enemy.bulletRankInfluence.speedHigh = 0.15;
        enemy.bulletSpawnDescriptor.spawnSound = 7;
        enemy.bulletSpawnDescriptor.transformSound = 25;
        enemy.laserSpawnDescriptor.transformSound = -1;
        enemy.minimumPlayerDistanceSquared = 1024.0;
        enemy
    }

    pub fn ClampPosition(&mut self) {
        if !self.clampPosition {
            return;
        }
        let bounds = self.movementBounds;
        if self.position.x < bounds.lower.x {
            self.position.x = bounds.lower.x;
        } else if self.position.x > bounds.upper.x {
            self.position.x = bounds.upper.x;
        }
        if self.position.y < bounds.lower.y {
            self.position.y = bounds.lower.y;
        } else if self.position.y > bounds.upper.y {
            self.position.y = bounds.upper.y;
        }
    }

    pub fn IntegrateVelocity(&mut self) {
        self.lastFrameDisplacement = self.position - self.previousPosition;
        self.previousPosition = self.position;
        if self.mirrorMovementX {
            self.position.x -= framerateMultiplier * self.velocity.x;
        } else {
            self.position.x += framerateMultiplier * self.velocity.x;
        }
        self.position.y += framerateMultiplier * self.velocity.y;
        self.position.z += framerateMultiplier * self.velocity.z;
    }

    pub fn UpdateMovement(&mut self) {
        match self.movementMode {
            ENEMY_MOVEMENT_MODE_ORBIT => {
                self.orbitAngle =
                    AddNormalizeAngle(self.orbitAngle, framerateMultiplier * self.orbitAngularVelocity);
                self.orbitRadius += framerateMultiplier * self.radialVelocity;
                let mut polar = Float3::default();
                polar.FromAngleMagnitude(self.orbitAngle, self.orbitRadius);
                self.velocity.x = polar.x + self.movementInterpolationOrigin.x - self.position.x;
                self.velocity.y = polar.y + self.movementInterpolationOrigin.y - self.position.y;
                self.movementAngle = VectorAngle(self.velocity.y, self.velocity.x);
                self.CountDownMovement();
            }
            ENEMY_MOVEMENT_MODE_POLAR => {
                self.movementAngle =
                    AddNormalizeAngle(self.movementAngle, framerateMultiplier * self.angularVelocity);
                self.speed += framerateMultiplier * self.acceleration;
                self.velocity.FromAngleMagnitude(self.movementAngle, self.speed);
                self.velocity.z = 0.0;
                self.CountDownMovement();
            }
            ENEMY_MOVEMENT_MODE_INTERPOLATED => {
                self.movementTimer.Decrement(1);
                let mut progress = 1.0 - self.movementTimer.current as f32 / self.movementDuration.max(1) as f32;
                if progress < 0.0 {
                    progress = 0.0;
                }
                progress = Ease(i32::from(self.movementEasing), progress);
                self.velocity = self.movementInterpolationOrigin + self.movementInterpolationDelta * progress
                    - self.position;
                if self.mirrorMovementX {
                    self.velocity.x = -self.velocity.x;
                }
                self.movementAngle = VectorAngle(self.velocity.y, self.velocity.x);
                if self.movementTimer.current <= 0 {
                    self.movementMode = ENEMY_MOVEMENT_MODE_NONE;
                    self.position = self.movementInterpolationOrigin + self.movementInterpolationDelta;
                    self.velocity = Float3::default();
                }
            }
            _ => {}
        }
    }

    fn CountDownMovement(&mut self) {
        if self.movementDuration > 0 {
            self.movementTimer.Decrement(1);
            if self.movementTimer.current <= 0 {
                self.movementMode = ENEMY_MOVEMENT_MODE_NONE;
            }
        }
    }

    pub fn ResetBulletRankInfluence(&mut self) {
        self.bulletRankInfluence = EnemyBulletRankInfluence {
            speedLow: -0.5,
            speedHigh: 0.5,
            ..EnemyBulletRankInfluence::default()
        };
    }

    pub fn ReleaseChildEclBlocks(&mut self) {
        for block in &mut self.childEclBlocks {
            *block = None;
        }
    }
}

/// Shared easing curves (EclEasingMode).
pub fn Ease(mode: i32, progress: f32) -> f32 {
    let rest = 1.0 - progress;
    match mode {
        1 => progress * progress,
        2 => progress * progress * progress,
        3 => progress * progress * progress * progress,
        4 => 1.0 - rest * rest,
        5 => 1.0 - rest * rest * rest,
        6 => 1.0 - rest * rest * rest * rest,
        _ => progress,
    }
}

#[derive(Default)]
pub struct EnemyManager {
    pub spawnTemplate: Box<Enemy>,
    pub enemies: Vec<Option<Box<Enemy>>>,
    /// Also true for the enemy that is currently taken out of its slot.
    pub occupied: Vec<bool>,
    pub bosses: [Option<usize>; 8],
    pub timelines: Vec<EclTimeline>,
    pub activeEnemyCount: i32,
    pub timelineEventSlots: [i32; 4],
    pub suppressTimelineSpawns: i32,
    pub lastSpawnFailed: bool,
    pub spawnDepth: u32,
    pub opcode163Value: i32,
    pub enemyDropCounter: u32,
    pub enemyDropScheduleIndex: usize,
    pub attachCounter: u32,
}

impl EnemyManager {
    pub fn Initialize(&mut self) {
        self.spawnTemplate = Box::new(Enemy::new());
        self.enemies = (0..MAX_ENEMIES).map(|_| None).collect();
        self.occupied = vec![false; MAX_ENEMIES];
        self.bosses = [None; 8];
        self.timelines = vec![EclTimeline::default(); 16];
        self.timelineEventSlots = [-1; 4];
    }

    /// (attach sequence, slot) of every child that is in its slot.
    pub fn ChildrenOf(&self, parent: usize) -> Vec<(u32, usize)> {
        self.enemies
            .iter()
            .enumerate()
            .filter_map(|(slot, enemy)| match enemy {
                Some(enemy) if enemy.parentEnemy == Some(parent) => Some((enemy.attachSequence, slot)),
                _ => None,
            })
            .collect()
    }

    pub fn CountChildren(&self, parent: usize) -> i32 {
        self.enemies.iter().flatten().filter(|enemy| enemy.parentEnemy == Some(parent)).count() as i32
    }
}

fn KillEnemy(eclManager: &EclManager, enemy: &mut Enemy) {
    if enemy.boss || enemy.noDeath {
        return;
    }
    enemy.life = 0;
    enemy.parentEnemy = None;
    if enemy.deathCallbackSubId >= 0 {
        eclManager.CallEclSub(&mut enemy.activeEclContext, enemy.deathCallbackSubId);
        enemy.deathCallbackSubId = -1;
    }
}

impl Globals {
    pub fn SpawnEnemy1(
        &mut self,
        eclSubroutineId: i32,
        position: Float3,
        life: i32,
        itemDropType: i32,
        score: i32,
        mirrorMovementX: bool,
    ) -> Option<usize> {
        let mut enemy = self.PrepareEnemy(position, life)?;
        enemy.mirrorMovementX = mirrorMovementX;
        self.eclManager.CallEclSub(&mut enemy.activeEclContext, eclSubroutineId as i16);
        self.FinishSpawn(enemy, -1, itemDropType, score)
    }

    pub fn SpawnEnemy2(
        &mut self,
        eclSubroutineId: i32,
        position: Float3,
        life: i32,
        itemDropType: i32,
        score: i32,
        context: &EnemyEclContext,
    ) -> Option<usize> {
        let mut enemy = self.PrepareEnemy(position, life)?;
        self.eclManager.CallEclSub(&mut enemy.activeEclContext, eclSubroutineId as i16);
        enemy.activeEclContext.CopyVariables(context);
        self.FinishSpawn(enemy, life, itemDropType, score)
    }

    fn PrepareEnemy(&mut self, position: Float3, life: i32) -> Option<Box<Enemy>> {
        let slot = self.enemyManager.occupied.iter().position(|&used| !used);
        let Some(slot) = slot.filter(|_| self.enemyManager.spawnDepth < MAX_SPAWN_DEPTH) else {
            self.enemyManager.lastSpawnFailed = true;
            return None;
        };
        let mut enemy = self.enemyManager.spawnTemplate.clone();
        enemy.enemyIndex = slot;
        enemy.playerShotHitAccumulator = self.player.damageAccumulatorThreshold;
        if life >= 0 {
            enemy.life = life;
        }
        enemy.position = position;
        Some(enemy)
    }

    fn FinishSpawn(
        &mut self,
        mut enemy: Box<Enemy>,
        lifeAfterEcl: i32,
        itemDropType: i32,
        score: i32,
    ) -> Option<usize> {
        let slot = enemy.enemyIndex;
        self.enemyManager.occupied[slot] = true;
        self.enemyManager.spawnDepth += 1;
        let ok = self.RunEcl(&mut enemy);
        self.enemyManager.spawnDepth -= 1;
        self.enemyManager.lastSpawnFailed = !ok;
        if !ok {
            self.enemyManager.occupied[slot] = false;
            return None;
        }
        enemy.displayColor = enemy.vm.color1;
        enemy.itemDropType = i32::from(itemDropType as i8);
        if lifeAfterEcl >= 0 {
            enemy.life = lifeAfterEcl;
        }
        if score >= 0 {
            enemy.score = score;
        }
        enemy.maxLife = enemy.life;
        enemy.phaseStartingLife = enemy.maxLife;
        self.enemyManager.enemies[slot] = Some(enemy);
        Some(slot)
    }

    pub fn ParentChainDepth(&self, enemy: &Enemy) -> i32 {
        match enemy.parentEnemy {
            None => self.enemyManager.CountChildren(enemy.enemyIndex),
            // The caller's enemy is out of its slot, so count it separately.
            Some(parent) => self.enemyManager.CountChildren(parent) + 1,
        }
    }

    pub fn DetachEnemyChain(&mut self, enemy: &mut Enemy) {
        if enemy.parentEnemy.is_none() {
            for child in self.enemyManager.enemies.iter_mut().flatten() {
                if child.parentEnemy != Some(enemy.enemyIndex) {
                    continue;
                }
                if child.inheritParentPosition {
                    child.positionOffset = enemy.position;
                }
                child.suppressDeathEffects = true;
                child.parentEnemy = None;
                child.itemDropType = -2;
                child.powerOrPointItemDropCount = 0;
                child.pointItemDropCount = 0;
            }
        }
        enemy.parentEnemy = None;
    }

    pub fn ApplyDamageToParent(&mut self, enemy: &Enemy, amount: i32) {
        let Some(index) = enemy.parentEnemy else {
            return;
        };
        let Some(Some(parent)) = self.enemyManager.enemies.get_mut(index) else {
            return;
        };
        let maxHp = parent.lifeCallbackThresholds.iter().fold(0i32, |highest, &value| highest.max(value));
        let mut damage = amount / 2;
        if parent.damageReductionTimer > 0 {
            damage = if parent.boss { damage / 9 } else { 0 };
        }
        if damage == 0 {
            return;
        }
        parent.life -= damage;
        if parent.life <= maxHp {
            parent.life = maxHp;
        }
    }

    pub fn Despawn(&mut self, enemy: &mut Enemy) {
        self.DetachEnemyChain(enemy);
        if enemy.deathMode == 0 {
            enemy.active = false;
        }
        if enemy.boss {
            if enemy.bossSlot < 4 {
                self.bossPresent = false;
                enemy.boss = false;
            }
            if let Some(boss) = self.enemyManager.bosses.get_mut(usize::from(enemy.bossSlot)) {
                *boss = None;
            }
        }
        enemy.lifeCallbackThresholds = [-1; 4];
        enemy.timerCallbackThresholdFrames = -1;
        enemy.ReleaseChildEclBlocks();
    }

    /// `current` is the enemy that is out of its slot, if there is one.
    pub fn KillAllNonBossEnemies(&mut self, current: Option<&mut Enemy>) {
        for enemy in self.enemyManager.enemies.iter_mut().flatten() {
            KillEnemy(&self.eclManager, enemy);
        }
        if let Some(enemy) = current {
            KillEnemy(&self.eclManager, enemy);
        }
    }

    /// Life and timer callbacks end a phase: every non-boss enemy dies.
    fn ClearNonBossForPhase(&mut self) {
        for enemy in self.enemyManager.enemies.iter_mut().flatten() {
            if enemy.boss {
                continue;
            }
            enemy.life = 0;
            if enemy.deathCallbackSubId >= 0 {
                self.eclManager.CallEclSub(&mut enemy.activeEclContext, enemy.deathCallbackSubId);
                enemy.deathCallbackSubId = -1;
            }
        }
    }

    fn ResetForNewPhase(&mut self, enemy: &mut Enemy) {
        enemy.ReleaseChildEclBlocks();
        enemy.ResetBulletRankInfluence();
        enemy.activeEclCallStackDepth = 0;
        enemy.mainEclCallStackDepth = 0;
        enemy.bulletSpawnDescriptor = self.enemyManager.spawnTemplate.bulletSpawnDescriptor;
        enemy.shootIntervalFrames = 0;
        if enemy.boss {
            self.GrantInvulnerability(70);
        }
    }

    pub fn HandleLifeCallback(&mut self, enemy: &mut Enemy) -> bool {
        for i in 0..4 {
            let threshold = enemy.lifeCallbackThresholds[i];
            if threshold < 0 || enemy.life >= threshold {
                continue;
            }
            enemy.life = threshold;
            enemy.phaseStartingLife = threshold;
            self.eclManager.CallEclSub(&mut enemy.activeEclContext, enemy.lifeCallbackSubIds[i] as i16);
            enemy.lifeCallbackThresholds[i] = -1;
            enemy.timerCallbackThresholdFrames = -1;
            self.ResetForNewPhase(enemy);
            self.DetachEnemyChain(enemy);
            self.ClearNonBossForPhase();
            return true;
        }
        false
    }

    pub fn HandleTimerCallback(&mut self, enemy: &mut Enemy) -> bool {
        if enemy.bossTimer.current < enemy.timerCallbackThresholdFrames {
            return false;
        }
        let mut maxThreshold = 0;
        let mut selected = None;
        for i in 0..4 {
            if maxThreshold < enemy.lifeCallbackThresholds[i] {
                maxThreshold = enemy.lifeCallbackThresholds[i];
                selected = Some(i);
            }
        }
        if let Some(i) = selected {
            enemy.life = maxThreshold;
            enemy.phaseStartingLife = maxThreshold;
            enemy.lifeCallbackThresholds[i] = -1;
        }
        self.eclManager.CallEclSub(&mut enemy.activeEclContext, enemy.timerCallbackSubId as i16);
        enemy.timerCallbackThresholdFrames = -1;
        enemy.timerCallbackSubId = i32::from(enemy.deathCallbackSubId);
        enemy.bossTimer.SetCurrent(0);
        if !enemy.timeoutSpell {
            self.RemoveAllBullets(4);
        }
        self.DetachEnemyChain(enemy);
        self.ClearNonBossForPhase();
        self.ResetForNewPhase(enemy);
        true
    }

    pub fn DropItems(&mut self, enemy: &mut Enemy, bombHit: bool) {
        let state = i32::from(bombHit);
        if enemy.itemDropType >= 0 {
            self.SpawnItem(enemy.worldPosition, enemy.itemDropType, state);
        } else if enemy.itemDropType == -1 {
            if self.enemyManager.enemyDropCounter % 3 == 0 {
                let index = self.enemyManager.enemyDropScheduleIndex % 32;
                self.SpawnItem(enemy.worldPosition, i32::from(g_EnemyDropSchedule[index]), state);
                self.enemyManager.enemyDropScheduleIndex = (index + 1) % 32;
            }
            self.enemyManager.enemyDropCounter = self.enemyManager.enemyDropCounter.wrapping_add(1);
        }
        let power = enemy.powerOrPointItemDropCount.clamp(0, 256);
        for _ in 0..power {
            let position = self.ScatteredPosition(enemy.worldPosition);
            let kind = if self.gameManager.power < MAX_POWER { ITEM_POWER_SMALL } else { ITEM_POINT };
            self.SpawnItem(position, kind, ITEM_STATE_DEFAULT);
        }
        for _ in 0..enemy.pointItemDropCount.clamp(0, 256) {
            let position = self.ScatteredPosition(enemy.worldPosition);
            self.SpawnItem(position, ITEM_POINT, ITEM_STATE_DEFAULT);
        }
        enemy.powerOrPointItemDropCount = 0;
        enemy.pointItemDropCount = 0;
    }

    /// Up to 64 pixels away on both axes.
    pub fn ScatteredPosition(&mut self, mut position: Float3) -> Float3 {
        position.x += self.anmManager.rng.GetRandomF32() * 128.0 - 64.0;
        position.y += self.anmManager.rng.GetRandomF32() * 128.0 - 64.0;
        position
    }

    pub fn UpdateYoukaiAlignment(&mut self, enemy: &mut Enemy) {
        let youkai = self.player.IsYoukai();
        if !enemy.youkaiAligned && youkai {
            enemy.drawGroup = 0;
        } else if enemy.youkaiAligned && !youkai {
            enemy.drawGroup = 2;
        }
        enemy.youkaiAligned = youkai;
        enemy.eclDifficultyMaskOverride = if youkai { 64 } else { 32 };
    }
}
