//! Bullets and lasers (BulletManager.cpp). Item drops, sounds and draw-time
//! effects are not ported; grazing and hits use the stand-in in Player.rs.

use crate::th08::{DrawList, Globals, SetAndExecuteScriptIdx, ANM_FILE_SLOT_BULLET_AND_EFFECT};
use crate::AnmManager::{AnmLoaded, AnmVm};
use crate::Float3::Float3;
use crate::Global::AddNormalizeAngle;
use crate::ItemManager::{ITEM_POINT_STAR, ITEM_STATE_AUTOCOLLECT};
use crate::Supervisor::{framerateMultiplier, ZunTimer};
use crate::ZunColor::{COLOR_A, COLOR_WHITE};
use crate::ZunMath::{VectorAngle, ZUN_PI};

pub const MAX_BULLETS: usize = 0x600;
pub const MAX_LASERS: usize = 0x100;
const MAX_BULLET_TYPES: usize = 0x20;
const MAX_CHILD_PATTERN_DEPTH: u32 = 4;

pub const BULLET_TRANSFORM_DECELERATE: u32 = 0x1;
pub const BULLET_TRANSFORM_SPAWN_FAST: u32 = 0x2;
pub const BULLET_TRANSFORM_SPAWN_NORMAL: u32 = 0x4;
pub const BULLET_TRANSFORM_SPAWN_SLOW: u32 = 0x8;
pub const BULLET_TRANSFORM_ACCELERATE_VECTOR: u32 = 0x10;
pub const BULLET_TRANSFORM_ACCELERATE_POLAR: u32 = 0x20;
pub const BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE: u32 = 0x40;
pub const BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED: u32 = 0x80;
pub const BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE: u32 = 0x100;
pub const BULLET_TRANSFORM_BOUNCE_ALL_EDGES: u32 = 0x400;
pub const BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM: u32 = 0x800;
pub const BULLET_TRANSFORM_CANCEL_IMMUNE: u32 = 0x1000;
pub const BULLET_TRANSFORM_SET_CULL_DELAY: u32 = 0x2000;
pub const BULLET_TRANSFORM_SET_SPRITE: u32 = 0x4000;
pub const BULLET_TRANSFORM_WAIT: u32 = 0x20000;
pub const BULLET_TRANSFORM_DESPAWN: u32 = 0x40000;
pub const BULLET_TRANSFORM_ECL_EX_TRIGGER_MARKER: u32 = 0x100000;
pub const BULLET_TRANSFORM_WRAP_X: u32 = 0x400000;
pub const BULLET_TRANSFORM_WRAP_Y: u32 = 0x800000;
pub const BULLET_TRANSFORM_SPAWN_CHILD_PATTERN: u32 = 0x1000000;

const BOUNCE: u32 = BULLET_TRANSFORM_BOUNCE_ALL_EDGES | BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM;
const DIRECTION_CHANGE: u32 = BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE
    | BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED
    | BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE;

pub const BULLET_STATE_UNUSED: u16 = 0;
pub const BULLET_STATE_FIRED: u16 = 1;
pub const BULLET_STATE_SPAWNING_FAST: u16 = 2;
pub const BULLET_STATE_SPAWNING_NORMAL: u16 = 3;
pub const BULLET_STATE_SPAWNING_SLOW: u16 = 4;
pub const BULLET_STATE_DESPAWNING: u16 = 5;

pub const LASER_STATE_STARTING: u8 = 0;
pub const LASER_STATE_ACTIVE: u8 = 1;
pub const LASER_STATE_DESPAWNING: u8 = 2;

const g_BulletSpriteOffsetSmall: [i32; 16] = [0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 0];
const g_BulletSpriteOffsetMedium: [i32; 8] = [0, 1, 1, 2, 2, 3, 4, 0];

/// bullet, spawn fast, spawn normal, spawn slow, despawn
const g_BulletSpriteScripts: [[i32; 5]; 21] = [
    [0, 18, 19, 20, 15], [1, 21, 22, 23, 16], [2, 21, 22, 23, 16],
    [3, 21, 22, 23, 16], [4, 21, 22, 23, 16], [5, 21, 22, 23, 16],
    [6, 21, 22, 23, 16], [7, 24, 24, 24, 17], [8, 24, 24, 24, 17],
    [9, 24, 24, 24, 17], [25, 27, 27, 27, 26], [106, 21, 22, 23, 16],
    [107, 21, 22, 23, 16], [108, 21, 22, 23, 16], [109, 24, 24, 24, 17],
    [110, 24, 24, 24, 17], [111, 21, 22, 23, 16], [112, 21, 22, 23, 16],
    [113, 24, 24, 24, 17], [114, 24, 24, 24, 17], [115, 24, 24, 24, 17],
];

/// The payload union is kept in its raw form: float0, float1, int0, int1.
#[derive(Clone, Copy, Default)]
pub struct BulletTransformRecord {
    pub float0: f32,
    pub float1: f32,
    pub int0: i32,
    pub int1: i32,
    pub kind: u32,
    pub allowWhileActive: i32,
}

#[derive(Clone, Copy, Default)]
pub struct BulletSpawnDescriptor {
    pub bulletType: i16,
    pub color: i16,
    pub position: Float3,
    pub angle: f32,
    pub angleStep: f32,
    pub speed1: f32,
    pub speed2: f32,
    pub transforms: [BulletTransformRecord; 18],
    pub laserStartOffset: f32,
    pub laserEndOffset: f32,
    pub laserStartLength: f32,
    pub laserWidth: f32,
    pub laserStartTime: i32,
    pub laserDuration: i32,
    pub laserDespawnDuration: i32,
    pub laserHitboxStartTime: i32,
    pub laserHitboxEndDelay: i32,
    pub count1: i16,
    pub count2: i16,
    pub aimMode: u16,
    pub transformFlags: u32,
    pub spawnSound: i32,
    pub transformSound: i32,
    pub transformStartIndex: i32,
}

#[derive(Clone, Copy, Default)]
pub struct BulletTypeSprites {
    pub bulletVm: AnmVm,
    pub spawnFastVm: AnmVm,
    pub spawnNormalVm: AnmVm,
    pub spawnSlowVm: AnmVm,
    pub despawnVm: AnmVm,
    pub collisionSize: Float3,
    pub spriteHeightPx: u8,
    pub drawBucketIndex: u8,
}

/// float0/float1/int0..2 stand for the unions of the original.
#[derive(Clone, Copy, Default)]
pub struct BulletExState {
    pub timer: ZunTimer,
    pub float0: f32,
    pub float1: f32,
    pub vector: Float3,
    pub int0: i32,
    pub int1: i32,
    pub int2: i32,
}

const STATE_DECELERATION: usize = 0;
const STATE_VECTOR_ACCELERATION: usize = 1;
const STATE_POLAR_ACCELERATION: usize = 2;
const STATE_DIRECTION_CHANGE: usize = 3;
const STATE_BOUNDARY_BOUNCE: usize = 4;
const STATE_WAIT: usize = 5;
const STATE_WRAP: usize = 6;

#[derive(Clone, Copy, Default)]
pub struct Bullet {
    pub sprites: BulletTypeSprites,
    pub position: Float3,
    pub velocity: Float3,
    pub speed: f32,
    pub angle: f32,
    pub stateTimer: ZunTimer,
    pub activeTimer: ZunTimer,
    pub offscreenCullDelayFrames: i32,
    pub activeTransformFlags: u32,
    pub transformFlags: u32,
    pub color: i16,
    pub state: u16,
    pub offscreenFrames: u16,
    pub isGrazed: bool,
    pub cancelledDuringSpawn: bool,
    pub transformIndex: i32,
    pub transforms: [BulletTransformRecord; 18],
    pub exStates: [BulletExState; 7],
    pub collisionDisabled: bool,
    pub zoneTransitionCooldownFrames: i32,
    pub baseSpriteIndex: i32,
}

impl Bullet {
    pub fn Deactivate(&mut self) {
        self.state = BULLET_STATE_UNUSED;
        self.stateTimer.SetCurrent(0);
        self.activeTimer.SetCurrent(0);
    }

    fn SetVelocity(&mut self, angle: f32, magnitude: f32) {
        self.velocity.FromAngleMagnitude(angle, magnitude * framerateMultiplier);
    }

    /// Runs transform records until one has to wait. A child pattern is handed
    /// back to the caller to spawn, with a flag that says the parent fades.
    pub fn AdvanceTransformProgram(
        &mut self,
        bulletTypeSprites: &[BulletTypeSprites],
        bulletAnm: &AnmLoaded,
    ) -> Option<(BulletSpawnDescriptor, bool)> {
        loop {
            let index = usize::try_from(self.transformIndex).ok()?;
            let record = *self.transforms.get(index)?;
            if record.kind == 0 || (record.allowWhileActive == 0 && self.activeTransformFlags != 0) {
                return None;
            }
            if self.transformFlags & record.kind == 0 {
                self.transformIndex += 1;
                continue;
            }

            match record.kind {
                BULLET_TRANSFORM_DECELERATE => {
                    self.activeTransformFlags |= record.kind;
                    self.exStates[STATE_DECELERATION].timer.SetCurrent(0);
                }
                BULLET_TRANSFORM_ACCELERATE_VECTOR => {
                    self.activeTransformFlags |= record.kind;
                    let angle = if record.float1 > -990.0 { record.float1 } else { self.angle };
                    let state = &mut self.exStates[STATE_VECTOR_ACCELERATION];
                    state.float0 = record.float0;
                    state.float1 = angle;
                    state.timer.SetCurrent(0);
                    state.int0 = record.int0;
                    state.vector.FromAngleMagnitude(angle, framerateMultiplier * record.float0);
                }
                BULLET_TRANSFORM_ACCELERATE_POLAR => {
                    self.activeTransformFlags |= record.kind;
                    let state = &mut self.exStates[STATE_POLAR_ACCELERATION];
                    state.float0 = record.float0;
                    state.float1 = record.float1;
                    state.timer.SetCurrent(0);
                    state.int0 = record.int0;
                }
                BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE
                | BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED
                | BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE => {
                    self.activeTransformFlags |= record.kind;
                    let speed = if record.float1 > -999.0 { record.float1 } else { self.speed };
                    let state = &mut self.exStates[STATE_DIRECTION_CHANGE];
                    state.float1 = record.float0;
                    state.float0 = speed;
                    state.timer.SetCurrent(0);
                    state.int0 = record.int0;
                    state.int1 = record.int1;
                    state.int2 = 0;
                }
                BULLET_TRANSFORM_BOUNCE_ALL_EDGES | BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM => {
                    self.activeTransformFlags |= record.kind;
                    let speed = if record.float0 >= 0.0 { record.float0 } else { self.speed };
                    let state = &mut self.exStates[STATE_BOUNDARY_BOUNCE];
                    state.float0 = speed;
                    state.int1 = record.int0;
                    state.int0 = 0;
                }
                BULLET_TRANSFORM_WRAP_X | BULLET_TRANSFORM_WRAP_Y => {
                    self.activeTransformFlags |= record.kind;
                    self.exStates[STATE_WRAP].timer.SetCurrent(record.int0);
                }
                BULLET_TRANSFORM_WAIT => {
                    self.activeTransformFlags |= record.kind;
                    self.exStates[STATE_WAIT].timer.SetCurrent(record.int0);
                }
                BULLET_TRANSFORM_SET_CULL_DELAY => {
                    self.offscreenCullDelayFrames = record.int0;
                    self.transformIndex += 1;
                    continue;
                }
                BULLET_TRANSFORM_SET_SPRITE => {
                    let sprites = usize::try_from(record.int0).ok().and_then(|i| bulletTypeSprites.get(i));
                    if let Some(sprites) = sprites {
                        self.sprites = *sprites;
                        let sprite = self.sprites.bulletVm.activeSpriteIndex + record.int1;
                        bulletAnm.SetSprite(&mut self.sprites.bulletVm, sprite);
                    }
                    self.transformIndex += 1;
                    continue;
                }
                BULLET_TRANSFORM_DESPAWN => self.state = BULLET_STATE_DESPAWNING,
                // PLAY_SOUND: no sound yet.
                0x80000 => {
                    self.transformIndex += 1;
                    continue;
                }
                BULLET_TRANSFORM_SPAWN_CHILD_PATTERN => {
                    let packed = record.int0 as u32;
                    let mut pattern = BulletSpawnDescriptor {
                        position: self.position,
                        aimMode: ((packed & 0x7f00_0000) >> 24) as u16,
                        bulletType: ((packed & 0x00ff_0000) >> 16) as i16,
                        color: ((packed & 0x0000_ff00) >> 8) as i16,
                        transformStartIndex: (packed & 0xff) as i32,
                        count1: record.int1 as i16,
                        speed1: record.float0,
                        speed2: record.float1,
                        transformSound: -1,
                        ..BulletSpawnDescriptor::default()
                    };
                    let second = self.transforms.get(index + 1).copied().unwrap_or_default();
                    self.transformIndex += 1;
                    pattern.count2 = second.int0 as i16;
                    pattern.transformFlags = second.int1 as u32;
                    pattern.angle = second.float0;
                    pattern.angleStep = second.float1;
                    pattern.transforms = self.transforms;
                    self.transformIndex += 1;
                    let fadeParent = packed & 0x8000_0000 != 0;
                    if fadeParent {
                        self.state = BULLET_STATE_DESPAWNING;
                        self.transformIndex += 1;
                    }
                    return Some((pattern, fadeParent));
                }
                _ => {}
            }
            self.transformIndex += 1;
            return None;
        }
    }

    pub fn UpdateDeceleration(&mut self) {
        let timer = self.exStates[STATE_DECELERATION].timer.current;
        if timer <= 16 {
            let magnitude = 5.0 - (timer as f32 * 5.0) / 16.0;
            self.SetVelocity(self.angle, magnitude + self.speed);
        } else {
            self.activeTransformFlags ^= BULLET_TRANSFORM_DECELERATE;
        }
        self.exStates[STATE_DECELERATION].timer.Tick();
    }

    pub fn UpdateVectorAcceleration(&mut self) {
        let state = self.exStates[STATE_VECTOR_ACCELERATION];
        if state.timer.current >= state.int0 {
            self.activeTransformFlags &= !BULLET_TRANSFORM_ACCELERATE_VECTOR;
        } else {
            self.velocity += state.vector * framerateMultiplier;
            if self.velocity.x.abs() > 0.0001 || self.velocity.y.abs() > 0.0001 {
                self.angle = VectorAngle(self.velocity.y, self.velocity.x);
            }
        }
        self.exStates[STATE_VECTOR_ACCELERATION].timer.Tick();
    }

    pub fn UpdatePolarAcceleration(&mut self) {
        let state = self.exStates[STATE_POLAR_ACCELERATION];
        if state.timer.current >= state.int0 {
            self.activeTransformFlags &= !BULLET_TRANSFORM_ACCELERATE_POLAR;
        } else {
            self.angle = AddNormalizeAngle(self.angle, framerateMultiplier * state.float1);
            self.speed += framerateMultiplier * state.float0;
            self.SetVelocity(self.angle, self.speed);
        }
        self.exStates[STATE_POLAR_ACCELERATION].timer.Tick();
    }

    /// The three direction changes differ only in the new angle.
    pub fn UpdateDirectionChange(&mut self, kind: u32, angleToPlayer: f32) {
        let state = self.exStates[STATE_DIRECTION_CHANGE];
        let magnitude = if state.timer.current >= state.int0 {
            let completed = state.int2 + 1;
            self.exStates[STATE_DIRECTION_CHANGE].int2 = completed;
            if completed >= state.int1 {
                self.activeTransformFlags &= !kind;
            }
            self.angle = match kind {
                BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE => self.angle + state.float1,
                BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED => AddNormalizeAngle(angleToPlayer, state.float1),
                _ => state.float1,
            };
            self.speed = state.float0;
            self.exStates[STATE_DIRECTION_CHANGE].timer.SetCurrent(0);
            self.speed
        } else {
            self.speed - (state.timer.current as f32 * self.speed) / state.int0 as f32
        };
        self.SetVelocity(self.angle, magnitude);
        self.exStates[STATE_DIRECTION_CHANGE].timer.Tick();
    }

    pub fn UpdateBoundaryBounce(&mut self) {
        if self.position.x < 0.0 || self.position.x >= 384.0 {
            self.angle = AddNormalizeAngle(-self.angle - ZUN_PI, 0.0);
        }
        if self.position.y < 0.0
            || (self.position.y >= 448.0 && self.activeTransformFlags & BULLET_TRANSFORM_BOUNCE_ALL_EDGES != 0)
        {
            self.angle = -self.angle;
        }
        self.speed = self.exStates[STATE_BOUNDARY_BOUNCE].float0;
        self.SetVelocity(self.angle, self.speed);
        let state = &mut self.exStates[STATE_BOUNDARY_BOUNCE];
        state.int0 += 1;
        if state.int0 >= state.int1 {
            self.activeTransformFlags &= !BOUNCE;
        }
    }

    pub fn UpdateHorizontalWrap(&mut self) {
        if self.position.x < 0.0 {
            self.position.x += 384.0;
        } else if self.position.x > 384.0 {
            self.position.x -= 384.0;
        }
        self.CountDownWrap(BULLET_TRANSFORM_WRAP_X);
    }

    pub fn UpdateVerticalWrap(&mut self) {
        if self.position.y < 0.0 {
            self.position.y += 448.0;
        } else if self.position.y > 448.0 {
            self.position.y -= 448.0;
        }
        self.CountDownWrap(BULLET_TRANSFORM_WRAP_Y);
    }

    fn CountDownWrap(&mut self, flag: u32) {
        if self.exStates[STATE_WRAP].timer.current <= 0 {
            self.activeTransformFlags ^= flag;
        } else {
            self.exStates[STATE_WRAP].timer.Decrement(1);
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Laser {
    pub bodyVm: AnmVm,
    pub startCapVm: AnmVm,
    pub position: Float3,
    pub angle: f32,
    pub startOffset: f32,
    pub endOffset: f32,
    pub startLength: f32,
    pub width: f32,
    pub currentWidth: f32,
    pub speed: f32,
    pub startTime: i32,
    pub hitboxStartTime: i32,
    pub duration: i32,
    pub despawnDuration: i32,
    pub hitboxEndDelay: i32,
    pub inUse: bool,
    pub timer: ZunTimer,
    pub flags: u16,
    pub color: i16,
    pub state: u8,
    pub hideCapDuringStartup: u8,
}

impl Laser {
    pub fn Cancel(&mut self) {
        if self.inUse && self.state < LASER_STATE_DESPAWNING {
            self.state = LASER_STATE_DESPAWNING;
            self.timer.SetCurrent(0);
            self.width = self.currentWidth;
        }
    }
}

#[derive(Default)]
pub struct BulletManager {
    pub bulletTypeSprites: Vec<BulletTypeSprites>,
    pub bullets: Vec<Bullet>,
    pub lasers: Vec<Laser>,
    pub bulletCursor: usize,
    pub activeBulletCount: i32,
    pub spawnSuppressionFrames: i32,
    pub timer: ZunTimer,
    pub drawBuckets: [Vec<usize>; 6],
    pub childPatternDepth: u32,
}

impl BulletManager {
    pub fn Initialize(&mut self) {
        *self = BulletManager::default();
        self.bulletTypeSprites = vec![BulletTypeSprites::default(); MAX_BULLET_TYPES];
        self.bullets = vec![Bullet::default(); MAX_BULLETS];
        self.lasers = vec![Laser::default(); MAX_LASERS];
    }
}

impl Globals {
    /// Sets up the 21 bullet templates from etama.anm.
    pub fn BulletManager_AddedCallback(&mut self) {
        for (i, scripts) in g_BulletSpriteScripts.iter().enumerate() {
            let mut sprites = BulletTypeSprites::default();
            let vms = [
                &mut sprites.bulletVm,
                &mut sprites.spawnFastVm,
                &mut sprites.spawnNormalVm,
                &mut sprites.spawnSlowVm,
                &mut sprites.despawnVm,
            ];
            for (vm, &script) in vms.into_iter().zip(scripts.iter()) {
                self.SetAnmScript(ANM_FILE_SLOT_BULLET_AND_EFFECT, vm, script);
                vm.zWriteDisabled = true;
            }
            let height = sprites.bulletVm.spriteSize.y;
            sprites.spriteHeightPx = height as u8;
            let (size, bucket) = if height <= 8.0 {
                (4.0, 5)
            } else if height <= 16.0 {
                match scripts[0] {
                    2 | 4 | 6 | 106 | 107 | 108 | 111 | 112 => (4.0, 4),
                    // Case 5 falls through to 106 in the original.
                    5 => (4.0, 4),
                    _ => (6.0, 3),
                }
            } else if height <= 32.0 {
                match scripts[0] {
                    8 | 113 | 114 | 115 => (5.0, 2),
                    9 | 109 | 110 => (8.0, 1),
                    _ => (10.0, 1),
                }
            } else {
                (24.0, 0)
            };
            sprites.collisionSize = Float3::new(size, size, 0.0);
            sprites.drawBucketIndex = bucket;
            self.bulletManager.bulletTypeSprites[i] = sprites;
        }
    }

    pub fn SpawnBulletPattern(&mut self, descriptor: &mut BulletSpawnDescriptor) {
        if self.bulletManager.activeBulletCount >= MAX_BULLETS as i32 {
            return;
        }
        let angleToPlayer = self.player.AngleToPoint(&descriptor.position);
        'spawning: for j in 0..i32::from(descriptor.count2) {
            for i in 0..i32::from(descriptor.count1) {
                if !self.SpawnSingleBullet(descriptor, i, j, angleToPlayer) {
                    break 'spawning;
                }
            }
        }
    }

    fn SpawnSingleBullet(
        &mut self,
        descriptor: &BulletSpawnDescriptor,
        index1: i32,
        index2: i32,
        angleToPlayer: f32,
    ) -> bool {
        let Some(template) = usize::try_from(descriptor.bulletType)
            .ok()
            .and_then(|i| self.bulletManager.bulletTypeSprites.get(i).copied())
        else {
            return false;
        };
        let cursor = self.bulletManager.bulletCursor;
        let free = (0..MAX_BULLETS)
            .map(|k| (cursor + k) % MAX_BULLETS)
            .find(|&i| self.bulletManager.bullets[i].state == BULLET_STATE_UNUSED);
        let Some(slot) = free else {
            return false;
        };

        let d = descriptor;
        let rng = &mut self.anmManager.rng;
        let count1 = f32::from(d.count1);
        let mut speed = if d.count2 > 1 {
            d.speed1 - (d.speed1 - d.speed2) * index2 as f32 / f32::from(d.count2)
        } else {
            d.speed1
        };
        let around = index1 as f32 * (ZUN_PI * 2.0) / count1;
        let mut angle = 0.0f32;
        match d.aimMode {
            // FAN_AIMED, FAN
            0 | 1 => {
                if d.count1 & 1 != 0 {
                    angle += ((index1 + 1) / 2) as f32 * d.angleStep;
                } else {
                    angle += (index1 / 2) as f32 * d.angleStep + d.angleStep * 0.5;
                }
                if index1 & 1 != 0 {
                    angle *= -1.0;
                }
                if d.aimMode == 0 {
                    angle += angleToPlayer;
                }
                angle += d.angle;
            }
            // CIRCLE_AIMED, CIRCLE
            2 | 3 => {
                if d.aimMode == 2 {
                    angle += angleToPlayer;
                }
                angle += around;
                angle += index2 as f32 * d.angleStep + d.angle;
            }
            // OFFSET_CIRCLE_AIMED, OFFSET_CIRCLE
            4 | 5 => {
                if d.aimMode == 4 {
                    angle += angleToPlayer;
                }
                angle += ZUN_PI / count1;
                angle += around;
                angle += d.angle;
            }
            6 => angle = rng.GetRandomF32InRange(d.angle - d.angleStep) + d.angleStep,
            7 => {
                speed = rng.GetRandomF32InRange(d.speed1 - d.speed2) + d.speed2;
                angle += around;
                angle += index2 as f32 * d.angleStep + d.angle;
            }
            8 => {
                angle = rng.GetRandomF32InRange(d.angle - d.angleStep) + d.angleStep;
                speed = rng.GetRandomF32InRange(d.speed1 - d.speed2) + d.speed2;
            }
            _ => {}
        }

        let bulletAnm = &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
        let bullet = &mut self.bulletManager.bullets[slot];
        bullet.state = BULLET_STATE_FIRED;
        bullet.isGrazed = false;
        bullet.stateTimer.SetCurrent(0);
        bullet.collisionDisabled = false;
        bullet.activeTimer.SetCurrent(0);
        bullet.speed = speed;
        bullet.angle = AddNormalizeAngle(angle, 0.0);
        bullet.position = d.position;
        bullet.position.z = 0.1;
        bullet.SetVelocity(angle, speed);
        bullet.color = d.color;
        bullet.cancelledDuringSpawn = false;
        bullet.zoneTransitionCooldownFrames = 0;
        bullet.offscreenCullDelayFrames = 0;
        bullet.sprites.bulletVm = template.bulletVm;
        bullet.sprites.despawnVm = template.despawnVm;
        bullet.sprites.collisionSize = template.collisionSize;
        bullet.sprites.spriteHeightPx = template.spriteHeightPx;
        bullet.sprites.drawBucketIndex = template.drawBucketIndex;

        let color = i32::from(d.color);
        let height = bullet.sprites.bulletVm.spriteSize.y;
        let sprite = template.bulletVm.activeSpriteIndex + color;
        if bullet.sprites.bulletVm.activeSpriteIndex != sprite {
            bulletAnm.SetSprite(&mut bullet.sprites.bulletVm, sprite);
        }
        if bullet.sprites.despawnVm.activeSpriteIndex != template.despawnVm.activeSpriteIndex + color {
            let offset = SpriteOffset(height, color);
            bulletAnm.SetSprite(&mut bullet.sprites.despawnVm, template.despawnVm.activeSpriteIndex + offset);
        }

        let height = bullet.sprites.bulletVm.spriteSize.y;
        let spawn = if d.transformFlags & BULLET_TRANSFORM_SPAWN_FAST != 0 {
            Some((template.spawnFastVm, BULLET_STATE_SPAWNING_FAST))
        } else if d.transformFlags & BULLET_TRANSFORM_SPAWN_NORMAL != 0 {
            Some((template.spawnNormalVm, BULLET_STATE_SPAWNING_NORMAL))
        } else if d.transformFlags & BULLET_TRANSFORM_SPAWN_SLOW != 0 {
            Some((template.spawnSlowVm, BULLET_STATE_SPAWNING_SLOW))
        } else {
            None
        };
        if let Some((mut vm, state)) = spawn {
            let base = vm.activeSpriteIndex;
            bulletAnm.SetSprite(&mut vm, base + SpriteOffset(height, color));
            match state {
                BULLET_STATE_SPAWNING_FAST => bullet.sprites.spawnFastVm = vm,
                BULLET_STATE_SPAWNING_NORMAL => bullet.sprites.spawnNormalVm = vm,
                _ => bullet.sprites.spawnSlowVm = vm,
            }
            bullet.state = state;
            bullet.position -= bullet.velocity * 4.0;
        }

        bullet.transforms = d.transforms;
        bullet.transformFlags = d.transformFlags;
        bullet.activeTransformFlags = 0;
        bullet.transformIndex = d.transformStartIndex;
        let cancelImmune = bullet.transformFlags & BULLET_TRANSFORM_CANCEL_IMMUNE != 0;

        self.RunTransformProgram(slot);
        if self.bulletManager.spawnSuppressionFrames != 0 && !cancelImmune {
            self.bulletManager.bullets[slot].state = BULLET_STATE_DESPAWNING;
        }
        self.bulletManager.bulletCursor = (slot + 1) % MAX_BULLETS;
        true
    }

    fn RunTransformProgram(&mut self, slot: usize) {
        loop {
            let child = self.bulletManager.bullets[slot].AdvanceTransformProgram(
                &self.bulletManager.bulletTypeSprites,
                &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT],
            );
            let Some((mut pattern, fadeParent)) = child else {
                return;
            };
            if self.bulletManager.childPatternDepth < MAX_CHILD_PATTERN_DEPTH {
                self.bulletManager.childPatternDepth += 1;
                self.SpawnBulletPattern(&mut pattern);
                self.bulletManager.childPatternDepth -= 1;
            }
            if fadeParent {
                return;
            }
        }
    }

    pub fn SpawnLaserPattern(&mut self, descriptor: &BulletSpawnDescriptor) -> Option<usize> {
        if self.bulletManager.spawnSuppressionFrames != 0
            && descriptor.transformFlags & BULLET_TRANSFORM_SPAWN_NORMAL == 0
        {
            return Some(0);
        }
        let slot = self.bulletManager.lasers.iter().position(|laser| !laser.inUse)?;
        let angleToPlayer = self.player.AngleToPoint(&descriptor.position);
        let color = i32::from(descriptor.color);
        let file = ANM_FILE_SLOT_BULLET_AND_EFFECT;

        let laser = &mut self.bulletManager.lasers[slot];
        SetAndExecuteScriptIdx(
            &mut self.anmManager,
            &mut self.anmFiles,
            file,
            &mut laser.bodyVm,
            i32::from(descriptor.bulletType) + 10,
        );
        let sprite = laser.bodyVm.activeSpriteIndex + color;
        self.anmFiles[file].SetSprite(&mut laser.bodyVm, sprite);
        laser.startCapVm = AnmVm::default();
        laser.startCapVm.Initialize();
        laser.startCapVm.anmFileIndex = file;
        let capSprite = g_BulletSpriteOffsetSmall.get(color as usize).copied().unwrap_or(0) + 0x92;
        self.anmFiles[file].SetSprite(&mut laser.startCapVm, capSprite);
        laser.startCapVm.blendMode = 1;

        laser.position = descriptor.position;
        laser.color = descriptor.color;
        laser.inUse = true;
        laser.angle = descriptor.angle;
        if descriptor.aimMode == 0 {
            laser.angle += angleToPlayer;
        }
        laser.flags = descriptor.transformFlags as u16;
        laser.timer.SetCurrent(0);
        laser.startOffset = descriptor.laserStartOffset;
        laser.endOffset = descriptor.laserEndOffset;
        laser.startLength = descriptor.laserStartLength;
        laser.width = descriptor.laserWidth;
        laser.speed = descriptor.speed1;
        laser.startTime = descriptor.laserStartTime;
        laser.duration = descriptor.laserDuration;
        laser.despawnDuration = descriptor.laserDespawnDuration;
        laser.hitboxStartTime = descriptor.laserHitboxStartTime;
        laser.hitboxEndDelay = descriptor.laserHitboxEndDelay;
        laser.hideCapDuringStartup = 0;
        laser.state = if laser.startTime == 0 { LASER_STATE_ACTIVE } else { LASER_STATE_STARTING };
        Some(slot)
    }

    /// Mode 4 only starts the despawn animation; other modes turn the bullets
    /// into items, with the mode as item state.
    pub fn RemoveAllBullets(&mut self, mode: i32) {
        let mut cancelled = Vec::new();
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED || bullet.state == BULLET_STATE_DESPAWNING {
                continue;
            }
            if mode != 4 {
                cancelled.push(bullet.position);
                *bullet = Bullet::default();
            } else {
                bullet.state = BULLET_STATE_DESPAWNING;
            }
        }
        for laser in &mut self.bulletManager.lasers {
            if !laser.inUse || (laser.flags & 4 != 0 && mode != 4) {
                continue;
            }
            if mode != 4 && laser.state < LASER_STATE_DESPAWNING {
                AlongLaser(laser, &mut cancelled);
            }
            laser.Cancel();
            laser.hitboxEndDelay = 0;
        }
        for position in cancelled {
            self.SpawnItem(position, ITEM_POINT_STAR, mode);
        }
        self.bulletManager.spawnSuppressionFrames = 10;
    }

    /// Turns everything into point stars and returns the bonus.
    pub fn DespawnBullets(&mut self, maxScore: i32) -> i32 {
        let mut totalScore: i32 = 0;
        let mut score: i32 = 2000;
        let mut cancelled = Vec::new();
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED {
                continue;
            }
            cancelled.push(bullet.position);
            totalScore = totalScore.wrapping_add(score);
            score = (score + 20).min(maxScore);
            bullet.state = BULLET_STATE_DESPAWNING;
        }
        for laser in &mut self.bulletManager.lasers {
            if !laser.inUse {
                continue;
            }
            if laser.state < LASER_STATE_DESPAWNING {
                cancelled.push(laser.position);
                AlongLaser(laser, &mut cancelled);
            }
            laser.Cancel();
            laser.hitboxEndDelay = 0;
        }
        for position in cancelled {
            self.SpawnItem(position, ITEM_POINT_STAR, ITEM_STATE_AUTOCOLLECT);
        }
        self.bulletManager.spawnSuppressionFrames = 10;
        totalScore
    }

    pub fn RemoveBulletsInRadius(&mut self, position: &Float3, radius: f32) {
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED || bullet.state == BULLET_STATE_DESPAWNING {
                continue;
            }
            let delta = bullet.position - *position;
            if delta.x * delta.x + delta.y * delta.y + delta.z * delta.z <= radius * radius {
                *bullet = Bullet::default();
            }
        }
    }

    pub fn BulletManager_OnUpdate(&mut self) {
        self.bulletManager.activeBulletCount = 0;
        for bucket in &mut self.bulletManager.drawBuckets {
            bucket.clear();
        }
        // The original walks slot 0 first and then downwards from the end.
        for step in 0..MAX_BULLETS {
            self.UpdateBullet((MAX_BULLETS - step) % MAX_BULLETS);
        }
        for slot in 0..self.bulletManager.lasers.len() {
            if self.bulletManager.lasers[slot].inUse {
                let mut laser = self.bulletManager.lasers[slot];
                self.UpdateLaser(&mut laser);
                self.bulletManager.lasers[slot] = laser;
            }
        }
        if self.bulletManager.spawnSuppressionFrames != 0 {
            self.bulletManager.spawnSuppressionFrames -= 1;
        }
        self.bulletManager.timer.Tick();
    }

    fn UpdateBullet(&mut self, slot: usize) {
        let state = self.bulletManager.bullets[slot].state;
        if state == BULLET_STATE_UNUSED {
            return;
        }
        self.bulletManager.activeBulletCount += 1;

        let bullet = &mut self.bulletManager.bullets[slot];
        let anm = &mut self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
        match state {
            BULLET_STATE_SPAWNING_FAST | BULLET_STATE_SPAWNING_NORMAL | BULLET_STATE_SPAWNING_SLOW => {
                let (divisor, vm) = match state {
                    BULLET_STATE_SPAWNING_FAST => (2.0f32, &mut bullet.sprites.spawnFastVm),
                    BULLET_STATE_SPAWNING_NORMAL => (2.5, &mut bullet.sprites.spawnNormalVm),
                    _ => (3.0, &mut bullet.sprites.spawnSlowVm),
                };
                let finished = self.anmManager.ExecuteScript(anm, vm);
                bullet.activeTimer.Decrement(1);
                bullet.position += bullet.velocity * (1.0 / divisor);
                if !finished {
                    self.FinishBullet(slot);
                    return;
                }
                bullet.state = BULLET_STATE_FIRED;
                bullet.stateTimer.SetCurrent(0);
            }
            BULLET_STATE_DESPAWNING => {
                bullet.position += bullet.velocity * 0.5;
                if self.anmManager.ExecuteScript(anm, &mut bullet.sprites.despawnVm) {
                    bullet.Deactivate();
                } else {
                    self.FinishBullet(slot);
                }
                return;
            }
            BULLET_STATE_FIRED => {}
            _ => {
                self.FinishBullet(slot);
                return;
            }
        }

        self.RunTransformProgram(slot);

        let bullet = &mut self.bulletManager.bullets[slot];
        let size = bullet.sprites.bulletVm.spriteSize;
        let flags = bullet.activeTransformFlags;
        if flags != 0 {
            if flags & BULLET_TRANSFORM_DECELERATE != 0 {
                bullet.UpdateDeceleration();
            }
            if flags & BULLET_TRANSFORM_ACCELERATE_VECTOR != 0 {
                bullet.UpdateVectorAcceleration();
            }
            if flags & BULLET_TRANSFORM_ACCELERATE_POLAR != 0 {
                bullet.UpdatePolarAcceleration();
            }
            for kind in [
                BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE,
                BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE,
                BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED,
            ] {
                if flags & kind != 0 {
                    let aim = self.player.AngleToPoint(&bullet.position);
                    bullet.UpdateDirectionChange(kind, aim);
                }
            }
            if flags & BOUNCE != 0
                && !self.gameManager.IsWithinPlayfield(bullet.position.x, bullet.position.y, size.x, size.y)
            {
                bullet.UpdateBoundaryBounce();
            }
            if flags & BULLET_TRANSFORM_WRAP_X != 0 {
                bullet.UpdateHorizontalWrap();
            }
            if flags & BULLET_TRANSFORM_WRAP_Y != 0 {
                bullet.UpdateVerticalWrap();
            }
            if flags & BULLET_TRANSFORM_WAIT != 0 {
                if bullet.exStates[STATE_WAIT].timer.current <= 0 {
                    bullet.activeTransformFlags ^= BULLET_TRANSFORM_WAIT;
                } else {
                    bullet.exStates[STATE_WAIT].timer.Decrement(1);
                }
            }
        }

        if bullet.offscreenCullDelayFrames != 0 {
            bullet.offscreenCullDelayFrames -= 1;
        }
        if !self.gameManager.scriptedUpdateFreeze {
            bullet.position += bullet.velocity;
        }

        if bullet.offscreenCullDelayFrames == 0 {
            if !self.gameManager.IsWithinPlayfield(bullet.position.x, bullet.position.y, size.x, size.y) {
                if bullet.activeTransformFlags & (DIRECTION_CHANGE | BOUNCE) != 0 {
                    bullet.offscreenFrames = bullet.offscreenFrames.saturating_add(1);
                    if bullet.offscreenFrames >= 0x80 {
                        bullet.Deactivate();
                        return;
                    }
                } else {
                    if bullet.offscreenFrames == 0 {
                        bullet.Deactivate();
                        return;
                    }
                    bullet.offscreenFrames -= 1;
                }
            } else {
                bullet.offscreenFrames = 0;
            }
        }

        if !bullet.collisionDisabled {
            self.CollideBullet(slot);
        }

        let bullet = &mut self.bulletManager.bullets[slot];
        if bullet.sprites.bulletVm.currentInstruction.is_some() {
            self.anmManager
                .ExecuteScript(&mut self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT], &mut bullet.sprites.bulletVm);
        }
        self.FinishBullet(slot);
    }

    /// Graze, hit and cancel checks of a fired bullet.
    fn CollideBullet(&mut self, slot: usize) {
        let bullet = &self.bulletManager.bullets[slot];
        let position = bullet.position;
        let size = bullet.sprites.collisionSize;
        let immune = bullet.transformFlags & BULLET_TRANSFORM_CANCEL_IMMUNE != 0;
        let mut isGrazed = bullet.isGrazed;
        let young = bullet.activeTimer.current < 16;

        let result = if !isGrazed && !young {
            match self.CheckGrazeCollision(&position, &size) {
                1 => {
                    isGrazed = true;
                    self.CheckBulletCollision(&position, &size)
                }
                other => other,
            }
        } else {
            self.CheckBulletCollision(&position, &size)
        };

        self.bulletManager.bullets[slot].isGrazed = isGrazed;
        if result == 0 || (result == 2 && immune) {
            return;
        }
        self.bulletManager.bullets[slot].state = BULLET_STATE_DESPAWNING;
        if result == 2 && self.player.bulletCancelItemType >= 0 {
            let itemType = self.player.bulletCancelItemType;
            self.SpawnItem(position, itemType, ITEM_STATE_AUTOCOLLECT);
        }
    }

    /// The `updateTimers:` label.
    fn FinishBullet(&mut self, slot: usize) {
        let bullet = &mut self.bulletManager.bullets[slot];
        bullet.stateTimer.Tick();
        bullet.activeTimer.Tick();
        let bucket = usize::from(bullet.sprites.drawBucketIndex).min(5);
        self.bulletManager.drawBuckets[bucket].push(slot);
    }

    fn UpdateLaser(&mut self, laser: &mut Laser) {
        laser.endOffset += framerateMultiplier * laser.speed;
        if laser.endOffset - laser.startOffset > laser.startLength {
            laser.startOffset = laser.endOffset - laser.startLength;
        }
        if laser.startOffset < 0.0 {
            laser.startOffset = 0.0;
        }
        let length = laser.endOffset - laser.startOffset;
        let mut size = Float3::new(
            if laser.startOffset <= 0.0 { length } else { length * 0.7 },
            laser.width / 2.0,
            0.0,
        );
        let center = Float3::new(length / 2.0 + laser.startOffset + laser.position.x, laser.position.y, 0.0);
        if laser.bodyVm.spriteSize.x > 0.0 && laser.bodyVm.spriteSize.y > 0.0 {
            laser.bodyVm.scale.x = laser.width / laser.bodyVm.spriteSize.x;
            laser.bodyVm.scale.y = length / laser.bodyVm.spriteSize.y;
        }
        laser.bodyVm.rotation.z = AddNormalizeAngle(ZUN_PI / 2.0 + laser.angle, 0.0);
        laser.bodyVm.updateRotation = true;

        let fade = |laser: &mut Laser| {
            let alpha = (laser.timer.current as f32 * 255.0 / laser.startTime as f32) as i32;
            laser.bodyVm.color1.d3dColor = (alpha.clamp(0, 255) as u32) << 24;
        };

        if laser.state == LASER_STATE_STARTING {
            if laser.flags & 1 != 0 {
                fade(&mut *laser);
            } else {
                let rampWindow = laser.startTime.min(30);
                let width = if laser.startTime - rampWindow < laser.timer.current {
                    laser.timer.current as f32 * laser.width / laser.startTime as f32
                } else {
                    1.2
                };
                laser.currentWidth = width;
                laser.bodyVm.scale.x = width / 16.0;
                size.x = width / 2.0;
            }
            if laser.timer.current >= laser.hitboxStartTime {
                self.CalcLaserHitbox(center, size, laser.position, laser.angle, false);
            }
            if laser.timer.current >= laser.startTime {
                laser.timer.SetCurrent(0);
                laser.state = LASER_STATE_ACTIVE;
                laser.currentWidth = laser.width;
            }
        }
        if laser.state == LASER_STATE_ACTIVE {
            let graze = laser.timer.current % 20 == 0;
            self.CalcLaserHitbox(center, size, laser.position, laser.angle, graze);
            if laser.timer.current >= laser.duration {
                laser.timer.SetCurrent(0);
                laser.state = LASER_STATE_DESPAWNING;
                if laser.despawnDuration == 0 {
                    laser.inUse = false;
                    return;
                }
            }
        }
        if laser.state == LASER_STATE_DESPAWNING {
            if laser.flags & 1 != 0 {
                fade(&mut *laser);
            } else if laser.despawnDuration > 0 {
                let width = laser.width - laser.timer.current as f32 * laser.width / laser.despawnDuration as f32;
                laser.bodyVm.scale.x = width / 16.0;
                size.x = width / 2.0;
            }
            if laser.timer.current < laser.hitboxEndDelay {
                self.CalcLaserHitbox(center, size, laser.position, laser.angle, false);
            }
            if laser.timer.current >= laser.despawnDuration {
                laser.inUse = false;
                return;
            }
        }

        if laser.startOffset >= 640.0 {
            laser.inUse = false;
        }
        laser.timer.Tick();
        self.anmManager
            .ExecuteScript(&mut self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT], &mut laser.bodyVm);
    }

    pub fn BulletManager_OnDraw(&self, list: &mut DrawList) {
        for laser in self.bulletManager.lasers.iter().filter(|laser| laser.inUse) {
            let (sine, cosine) = laser.angle.sin_cos();
            let halfLength = (laser.endOffset - laser.startOffset) / 2.0 + laser.startOffset;
            let mut body = laser.bodyVm;
            body.pos = Float3::new(
                laser.position.x + cosine * halfLength,
                laser.position.y + sine * halfLength,
                0.06,
            );
            self.DrawVm(list, body);
            if (laser.startOffset < 16.0 || laser.speed == 0.0)
                && (laser.hideCapDuringStartup == 0 || laser.state != LASER_STATE_STARTING)
            {
                let mut cap = laser.startCapVm;
                cap.pos = Float3::new(
                    laser.position.x + cosine * laser.startOffset,
                    laser.position.y + sine * laser.startOffset,
                    0.05,
                );
                cap.color1.d3dColor = (laser.bodyVm.color1.d3dColor & 0xffffff) | 0xff000000;
                let mut scale = laser.width / 10.0 * ((16.0 - laser.startOffset) / 16.0);
                if scale <= 0.0 {
                    scale = laser.width / 10.0;
                }
                cap.scale.x = scale;
                cap.scale.y = scale;
                self.DrawVm(list, cap);
            }
        }

        for bucket in &self.bulletManager.drawBuckets {
            // Each bucket is a list that is pushed at the front.
            for &slot in bucket.iter().rev() {
                self.DrawSingleBullet(list, &self.bulletManager.bullets[slot]);
            }
        }
    }

    fn DrawSingleBullet(&self, list: &mut DrawList, bullet: &Bullet) {
        let mut vm = match bullet.state {
            BULLET_STATE_UNUSED => return,
            BULLET_STATE_SPAWNING_FAST => bullet.sprites.spawnFastVm,
            BULLET_STATE_SPAWNING_NORMAL => bullet.sprites.spawnNormalVm,
            BULLET_STATE_SPAWNING_SLOW => bullet.sprites.spawnSlowVm,
            BULLET_STATE_DESPAWNING => bullet.sprites.despawnVm,
            _ => bullet.sprites.bulletVm,
        };
        vm.pos = Float3::new(bullet.position.x, bullet.position.y, 0.05);
        if vm.color1.Get(COLOR_A) != 0 {
            vm.color1.d3dColor |= COLOR_WHITE & 0xffffff;
        }
        if vm.r#type != 0 {
            vm.rotation.z = AddNormalizeAngle(ZUN_PI / 2.0 + bullet.angle, 0.0);
        }
        self.DrawVm(list, vm);
    }
}

/// A position every 32 pixels of a laser, for cancel items.
fn AlongLaser(laser: &Laser, positions: &mut Vec<Float3>) {
    let (sine, cosine) = laser.angle.sin_cos();
    let mut radius = laser.startOffset;
    for _ in 0..64 {
        if laser.endOffset <= radius {
            break;
        }
        positions.push(Float3::new(cosine * radius + laser.position.x, sine * radius + laser.position.y, 0.0));
        radius += 32.0;
    }
}

fn SpriteOffset(height: f32, color: i32) -> i32 {
    let index = usize::try_from(color).unwrap_or(0);
    if height <= 16.0 {
        g_BulletSpriteOffsetSmall.get(index).copied().unwrap_or(0)
    } else if height <= 32.0 {
        g_BulletSpriteOffsetMedium.get(index).copied().unwrap_or(0)
    } else {
        color
    }
}
