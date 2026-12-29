//! Player movement, options, shots, collisions and death (Player.cpp).
//!
//! NOT ported: the bombs of PlayerBomb.cpp. The bomb here is a placeholder that
//! clears bullets and grants invulnerability. Effects and sounds are missing.

use crate::th08::{DrawList, Globals, SetAndExecuteScriptIdx, ANM_FILE_SLOT_PLAYER};
use crate::AnmManager::AnmVm;
use crate::Float3::{Float2, Float3};
use crate::Global::{AddNormalizeAngle, Rotate};
use crate::ItemManager::{
    ITEM_BOMB, ITEM_POWER_BIG, ITEM_POWER_FULL, ITEM_POWER_SMALL, ITEM_STATE_DEATH_DROP_SPREAD,
    ITEM_STATE_TIME_RISING, ITEM_TIME, ITEM_TIME_APEX_AUTOCOLLECT_REQUEST,
};
use crate::Supervisor::ZunTimer;
use crate::ZunColor::{COLOR_A, COLOR_B, COLOR_G, COLOR_R};
use crate::ZunMath::{VectorAngle, ZUN_2PI, ZUN_PI};

pub const TH_BUTTON_SHOOT: u32 = 0x1;
pub const TH_BUTTON_BOMB: u32 = 0x2;
pub const TH_BUTTON_FOCUS: u32 = 0x4;
pub const TH_BUTTON_UP: u32 = 0x10;
pub const TH_BUTTON_DOWN: u32 = 0x20;
pub const TH_BUTTON_LEFT: u32 = 0x40;
pub const TH_BUTTON_RIGHT: u32 = 0x80;

pub const PLAYER_STATE_ALIVE: u8 = 0;
pub const PLAYER_STATE_SPAWNING: u8 = 1;
pub const PLAYER_STATE_DYING: u8 = 2;
pub const PLAYER_STATE_INVULNERABLE: u8 = 3;

pub const PLAYER_FOCUS_MODE_UNFOCUSED: u8 = 0;
pub const PLAYER_FOCUS_MODE_FOCUSED: u8 = 1;
pub const PLAYER_FOCUS_MODE_UNINITIALIZED: u8 = 2;

const PLAYER_DIRECTION_NONE: u8 = 0;
const PLAYER_DIRECTION_UP: u8 = 1;
const PLAYER_DIRECTION_DOWN: u8 = 2;
const PLAYER_DIRECTION_LEFT: u8 = 3;
const PLAYER_DIRECTION_RIGHT: u8 = 4;
const PLAYER_DIRECTION_UP_LEFT: u8 = 5;
const PLAYER_DIRECTION_UP_RIGHT: u8 = 6;
const PLAYER_DIRECTION_DOWN_LEFT: u8 = 7;
const PLAYER_DIRECTION_DOWN_RIGHT: u8 = 8;

const PLAYER_OPTION_INACTIVE: u8 = 0;
const PLAYER_OPTION_INITIALIZING: u8 = 1;
const PLAYER_OPTION_ACTIVE: u8 = 2;
const PLAYER_OPTION_EXITING: u8 = 3;

const PLAYER_HOMING_OPTION_FOLLOWING_PLAYER: u8 = 0;
const PLAYER_HOMING_OPTION_MOVING_LEFT: u8 = 1;
const PLAYER_HOMING_OPTION_MOVING_RIGHT: u8 = 2;
const PLAYER_HOMING_OPTION_TRACKING_TARGET: u8 = 3;

pub const PLAYER_SHOT_INACTIVE: i16 = 0;
pub const PLAYER_SHOT_ACTIVE: i16 = 1;
pub const PLAYER_SHOT_HIT: i16 = 2;

pub const g_PlayerAnmFilenames: [&str; 12] = [
    "player00.anm", "player01.anm", "player02.anm", "player03.anm",
    "player00.anm", "player00.anm", "player01.anm", "player01.anm",
    "player02.anm", "player02.anm", "player03.anm", "player03.anm",
];
pub const g_Player1ShtFiles: [&str; 12] = [
    "ply00a.sht", "ply01a.sht", "ply02a.sht", "ply03a.sht",
    "ply00a.sht", "ply00as.sht", "ply01a.sht", "ply01as.sht",
    "ply02a.sht", "ply02as.sht", "ply03a.sht", "ply03as.sht",
];
pub const g_Player2ShtFile: [&str; 12] = [
    "ply00as.sht", "ply01as.sht", "ply02as.sht", "ply03as.sht",
    "ply00a.sht", "ply00as.sht", "ply01a.sht", "ply01as.sht",
    "ply02a.sht", "ply02as.sht", "ply03a.sht", "ply03as.sht",
];

// Option behaviours, in place of the function pointers (0 = none).
const UpdateHomingOption: u8 = 1;
const UpdateBombAnchorOption: u8 = 2;
const UpdateOrbitingOption: u8 = 3;
const UpdateModeSensitiveOrbitingOption: u8 = 4;
const UpdateFacingTrailOption: u8 = 5;
const UpdateModeSensitiveFacingOption: u8 = 6;
const UpdateTwinOrbitingOption: u8 = 7;

/// g_PlayerOptionUpdateCallbacks. An option with a behaviour is also drawn.
const g_PlayerOptionUpdateCallbacks: [[u8; 4]; 12] = [
    [1, 0, 0, 0], [2, 0, 0, 0], [3, 3, 3, 3], [7, 7, 0, 0],
    [0, 0, 0, 0], [1, 0, 0, 0], [0, 0, 0, 0], [2, 0, 0, 0],
    [0, 0, 0, 0], [4, 4, 4, 4], [0, 0, 6, 0], [7, 7, 0, 0],
];

#[derive(Clone, Copy, Default)]
pub struct PlayerShotDescriptor {
    pub fireInterval: i16,
    pub fireFrame: i16,
    pub positionOffset: Float2,
    pub hitboxSize: Float2,
    pub angle: f32,
    pub speed: f32,
    pub damage: i16,
    pub extremeGaugeBehavior: i16,
    pub sourceOptionIndex: i16,
    pub shotType: i16,
    pub animationIndex: i16,
    pub soundIndex: i16,
    pub spawnCallback: u32,
    pub updateCallback: u32,
    pub drawCallback: u32,
    pub collisionCallback: u32,
}

#[derive(Default)]
pub struct PlayerShotPowerLevel {
    pub minimumPower: i32,
    pub descriptors: Vec<PlayerShotDescriptor>,
}

#[derive(Default)]
pub struct PlayerRawShtFile {
    pub initialBombCount: f32,
    pub deathbombWindowFrames: i32,
    pub hurtboxSize: f32,
    pub grazeBoxSize: f32,
    pub itemAutoCollectSpeed: f32,
    pub itemCollectionBoxSize: f32,
    pub pointItemValueLine: f32,
    pub normalAxisSpeed: f32,
    pub focusedAxisSpeed: f32,
    pub normalDiagonalSpeed: f32,
    pub focusedDiagonalSpeed: f32,
    pub itemMovementSpeed: f32,
    pub shotPowerLevels: Vec<PlayerShotPowerLevel>,
}

fn Bytes<const N: usize>(data: &[u8], offset: usize) -> Option<[u8; N]> {
    let mut out = [0; N];
    out.copy_from_slice(data.get(offset..offset.checked_add(N)?)?);
    Some(out)
}

pub fn LoadShtFile(data: &[u8]) -> Option<PlayerRawShtFile> {
    let short = |offset: usize| Bytes(data, offset).map(i16::from_le_bytes);
    let int = |offset: usize| Bytes(data, offset).map(i32::from_le_bytes);
    let float = |offset: usize| Bytes(data, offset).map(f32::from_le_bytes);

    let count = short(2)?;
    if !(1..=32).contains(&count) {
        return None;
    }
    let mut header = PlayerRawShtFile {
        initialBombCount: float(4)?,
        deathbombWindowFrames: int(8)?,
        hurtboxSize: float(12)?,
        grazeBoxSize: float(16)?,
        itemAutoCollectSpeed: float(20)?,
        itemCollectionBoxSize: float(24)?,
        pointItemValueLine: float(28)?,
        normalAxisSpeed: float(36)?,
        focusedAxisSpeed: float(40)?,
        normalDiagonalSpeed: float(44)?,
        focusedDiagonalSpeed: float(48)?,
        itemMovementSpeed: float(52)?,
        shotPowerLevels: Vec::new(),
    };
    for level in 0..count as usize {
        let mut offset = int(56 + level * 8)? as usize;
        let mut powerLevel = PlayerShotPowerLevel { minimumPower: int(60 + level * 8)?, descriptors: Vec::new() };
        while short(offset)? >= 0 {
            if powerLevel.descriptors.len() >= 512 {
                return None;
            }
            powerLevel.descriptors.push(PlayerShotDescriptor {
                fireInterval: short(offset)?,
                fireFrame: short(offset + 2)?,
                positionOffset: Float2 { x: float(offset + 4)?, y: float(offset + 8)? },
                hitboxSize: Float2 { x: float(offset + 12)?, y: float(offset + 16)? },
                angle: float(offset + 20)?,
                speed: float(offset + 24)?,
                damage: short(offset + 28)?,
                extremeGaugeBehavior: short(offset + 30)?,
                sourceOptionIndex: short(offset + 32)?,
                shotType: short(offset + 34)?,
                animationIndex: short(offset + 36)?,
                soundIndex: short(offset + 38)?,
                spawnCallback: int(offset + 40)? as u32,
                updateCallback: int(offset + 44)? as u32,
                drawCallback: int(offset + 48)? as u32,
                collisionCallback: int(offset + 52)? as u32,
            });
            offset += 56;
        }
        header.shotPowerLevels.push(powerLevel);
    }
    Some(header)
}

#[derive(Clone, Copy, Default)]
pub struct PlayerCollisionRegion {
    pub center: Float2,
    pub radius: f32,
    pub radiusGrowth: f32,
    pub size: Float2,
    pub sizeGrowth: Float2,
    pub angle: f32,
    pub lifetime: i32,
    pub collisionValue: i32,
    pub damage: i32,
    pub hitAccumulator: i32,
    pub hitCap: i32,
    pub collisionInterval: i32,
    pub active: bool,
    pub mode: u8,
}

impl PlayerCollisionRegion {
    pub fn Reset(&mut self) {
        *self = PlayerCollisionRegion { collisionInterval: 1, ..PlayerCollisionRegion::default() };
    }
}

#[derive(Clone, Copy, Default)]
pub struct PlayerOptionState {
    pub vm: AnmVm,
    pub position: Float3,
    pub target: Float3,
    pub velocity: Float3,
    pub lifecycleState: u8,
    pub behaviorState: u8,
    pub optionIndex: usize,
    pub orbitAngle: f32,
    pub facingAngle: f32,
    pub timer: ZunTimer,
    pub updateCallback: u8,
}

#[derive(Clone, Copy, Default)]
pub struct PlayerShot {
    pub vm: AnmVm,
    pub position: Float3,
    pub positionHistory: [Float3; 32],
    pub hitboxSize: Float3,
    /// z holds the X offset of persistent shots.
    pub velocity: Float3,
    pub auxiliaryValue: f32,
    pub speed: f32,
    pub angle: f32,
    pub timer: ZunTimer,
    pub damage: i16,
    pub state: i16,
    pub shotType: i16,
    pub timelineIndex: usize,
    pub trailSegmentCount: i16,
    pub animationIndex: i16,
    pub tintInExtremeYoukai: bool,
    pub updateCallback: u32,
    pub drawCallback: u32,
    pub collisionCallback: u32,
    pub extremeGaugeBehavior: i16,
}

/// The reuse of EclTimeline for persistent shots in the original.
#[derive(Clone, Copy, Default)]
pub struct PlayerShotTimeline {
    pub timer: ZunTimer,
    pub instruction: Option<usize>,
}

#[derive(Default)]
pub struct Player {
    pub playerState: u8,
    pub focusMode: u8,
    pub deathbombPending: bool,
    pub isYoukai: bool,
    pub focusTransitionFrames: i32,
    pub mainVm: AnmVm,
    pub position: Float3,
    pub positionHistory: [Float3; 16],
    pub hurtboxHalfSize: Float3,
    pub grazeHalfSize: Float3,
    pub itemCollectionHalfSize: Float3,
    pub horizontalSpeedMultiplier: f32,
    pub verticalSpeedMultiplier: f32,
    pub optionStates: [PlayerOptionState; 4],
    /// Placeholder for PlayerBombState.
    pub bombActive: bool,
    pub bombTimer: i32,
    pub damageRegions: Vec<PlayerCollisionRegion>,
    pub cancelRegions: Vec<PlayerCollisionRegion>,
    pub shots: Vec<PlayerShot>,
    pub timelines: [PlayerShotTimeline; 3],
    pub deathbombWindowFrames: i32,
    pub bombInputLockFrames: i32,
    pub playerStateSlotCooldown: i32,
    pub primaryShtFile: PlayerRawShtFile,
    pub secondaryShtFile: PlayerRawShtFile,
    pub itemTimeOrbMode: i32,
    pub persistentShotDescriptors: [u32; 4],
    pub bulletCancelItemType: i32,
    pub movementDirection: u8,
    pub currentHorizontalSpeed: f32,
    pub tailPosition0: Float3,
    pub tailPosition1: Float3,
    /// Enemy slot.
    pub optionHomingTarget: Option<usize>,
    pub enemyTrackedPositionValid: bool,
    pub shotTimer: ZunTimer,
    pub gaugeShiftDelayTimer: i32,
    pub timeOrbGaugeChangeSuppressionTimer: i32,
    pub shootingGaugeChangeRampTimer: i32,
    pub timer: ZunTimer,
    pub baseShotAngle: f32,
    pub damageAccumulatorThreshold: i32,
    pub input: u32,
    /// For the web status line.
    pub hits: u32,
}

impl Player {
    /// The parts of AddedCallback that need no other subsystem.
    pub fn Initialize(&mut self, shotType: i32) {
        self.position = Float3::new(192.0, 448.0 - 64.0, 0.49);
        self.damageRegions = vec![PlayerCollisionRegion::default(); 192];
        self.cancelRegions = vec![PlayerCollisionRegion::default(); 192];
        for region in self.damageRegions.iter_mut().chain(self.cancelRegions.iter_mut()) {
            region.Reset();
        }
        self.hurtboxHalfSize = HalfSize(self.primaryShtFile.hurtboxSize);
        self.grazeHalfSize = HalfSize(self.primaryShtFile.grazeBoxSize);
        self.itemCollectionHalfSize = HalfSize(self.primaryShtFile.itemCollectionBoxSize);
        self.movementDirection = PLAYER_DIRECTION_NONE;
        self.playerState = PLAYER_STATE_SPAWNING;
        self.timer.SetCurrent(120);
        self.shots = vec![PlayerShot::default(); 128];
        self.shotTimer.SetCurrent(-1);
        self.baseShotAngle = -ZUN_PI / 2.0;
        self.verticalSpeedMultiplier = 1.0;
        self.horizontalSpeedMultiplier = 1.0;
        self.deathbombWindowFrames = self.primaryShtFile.deathbombWindowFrames;
        self.positionHistory = [self.position; 16];
        self.focusMode = PLAYER_FOCUS_MODE_UNINITIALIZED;
        self.damageAccumulatorThreshold = if shotType >= 4 && shotType & 1 == 0 { 27 } else { 40 };
        if shotType > 3 {
            self.InitializeOptions(shotType);
        }
    }

    fn InitializeOptions(&mut self, shotType: i32) {
        let row = g_PlayerOptionUpdateCallbacks[shotType.clamp(0, 11) as usize];
        for (index, option) in self.optionStates.iter_mut().enumerate() {
            *option = PlayerOptionState::default();
            option.updateCallback = row[index];
            if option.updateCallback != 0 {
                option.lifecycleState = PLAYER_OPTION_INITIALIZING;
                option.optionIndex = index;
            }
        }
    }

    pub fn IsYoukai(&self) -> bool {
        self.isYoukai
    }

    pub fn AngleToPoint(&self, position: &Float3) -> f32 {
        let xDelta = self.position.x - position.x;
        let yDelta = self.position.y - position.y;
        if yDelta == 0.0 && xDelta == 0.0 {
            return ZUN_PI / 2.0;
        }
        VectorAngle(yDelta, xDelta)
    }

    /// Direct movement for touch and mouse dragging. Not in the original.
    pub fn Move(&mut self, dx: f32, dy: f32) {
        if self.playerState == PLAYER_STATE_DYING || self.playerState == PLAYER_STATE_SPAWNING {
            return;
        }
        self.position.x = (self.position.x + dx).clamp(8.0, 376.0);
        self.position.y = (self.position.y + dy).clamp(16.0, 432.0);
    }

    pub fn CheckBulletCancelCollision(&mut self, position: &Float3) -> bool {
        for region in &mut self.cancelRegions {
            if !region.active {
                continue;
            }
            let dx = position.x - region.center.x;
            let dy = position.y - region.center.y;
            let hit = if region.radius != 0.0 {
                dx * dx + dy * dy < region.radius * region.radius
            } else if region.angle != 0.0 {
                let mut rotated = Float3::default();
                Rotate(&mut rotated, &Float3::new(dx, dy, 0.0), -region.angle);
                rotated.x.abs() <= region.size.x / 2.0 && rotated.y.abs() <= region.size.y / 2.0
            } else {
                dx.abs() <= region.size.x / 2.0 && dy.abs() <= region.size.y / 2.0
            };
            if hit {
                self.bulletCancelItemType = region.collisionValue;
                region.hitAccumulator += 1;
                return true;
            }
        }
        false
    }

    pub fn CalcItemBoxCollision(&self, position: &Float3, size: &Float3) -> bool {
        if self.playerState != PLAYER_STATE_ALIVE && self.playerState != PLAYER_STATE_INVULNERABLE {
            return false;
        }
        (self.position.x - position.x).abs() <= self.itemCollectionHalfSize.x + size.x / 2.0
            && (self.position.y - position.y).abs() <= self.itemCollectionHalfSize.y + size.y / 2.0
    }

    pub fn CreateRectCancelRegion(&mut self, center: Float3, width: f32, height: f32, value: i32, lifetime: i32) {
        if let Some(region) = self.cancelRegions.iter_mut().find(|region| !region.active) {
            region.Reset();
            region.active = true;
            region.center = Float2 { x: center.x, y: center.y };
            region.size = Float2 { x: width, y: height };
            region.lifetime = lifetime;
            region.collisionValue = value;
        }
    }

    pub fn CreateRectDamageRegion(&mut self, center: Float3, width: f32, height: f32, damage: i32, lifetime: i32) {
        if let Some(region) = self.damageRegions.iter_mut().find(|region| !region.active) {
            region.Reset();
            region.active = true;
            region.mode = 1;
            region.center = Float2 { x: center.x, y: center.y };
            region.size = Float2 { x: width, y: height };
            region.lifetime = lifetime;
            region.damage = damage;
        }
    }

    pub fn UpdateCollisionRegions(&mut self) {
        for region in self.damageRegions.iter_mut().chain(self.cancelRegions.iter_mut()) {
            if region.lifetime < 0 {
                continue;
            }
            region.lifetime -= 1;
            region.radius += region.radiusGrowth;
            region.size.x += region.sizeGrowth.x;
            region.size.y += region.sizeGrowth.y;
            if region.lifetime <= 0 {
                region.active = false;
            }
        }
    }

    fn InBox(&self, position: &Float3, size: &Float3, half: &Float3, margin: f32) -> bool {
        (self.position.x - position.x).abs() <= half.x + size.x / 2.0 + margin
            && (self.position.y - position.y).abs() <= half.y + size.y / 2.0 + margin
    }
}

fn HalfSize(size: f32) -> Float3 {
    Float3::new(size / 2.0, size / 2.0, 5.0)
}

impl Globals {
    /// The youkai gauge cannot be moved during a bomb unless forced.
    pub fn AddToYoukaiGauge(&mut self, amount: i32, forceUpdate: bool) {
        if self.player.bombActive && !forceUpdate {
            return;
        }
        self.gameManager.AddToYoukaiGauge(amount);
    }

    fn SetPlayerScript(&mut self, script: i32) {
        SetAndExecuteScriptIdx(
            &mut self.anmManager,
            &mut self.anmFiles,
            ANM_FILE_SLOT_PLAYER,
            &mut self.player.mainVm,
            script,
        );
    }

    /// Returns 1 on a hit and 2 if a cancel region removes the bullet.
    pub fn CheckBulletCollision(&mut self, position: &Float3, size: &Float3) -> i32 {
        self.player.bulletCancelItemType = 6;
        if self.player.CheckBulletCancelCollision(position) {
            return 2;
        }
        let half = self.player.hurtboxHalfSize;
        if !self.player.InBox(position, size, &half, 0.0) {
            return 0;
        }
        if self.player.playerState == PLAYER_STATE_ALIVE {
            self.Die();
        }
        1
    }

    pub fn CheckGrazeCollision(&mut self, position: &Float3, size: &Float3) -> i32 {
        self.player.bulletCancelItemType = 6;
        if self.player.CheckBulletCancelCollision(position) {
            return 2;
        }
        if self.player.playerState == PLAYER_STATE_DYING || self.player.playerState == PLAYER_STATE_SPAWNING {
            return 0;
        }
        let half = self.player.grazeHalfSize;
        if !self.player.InBox(position, size, &half, 20.0) {
            return 0;
        }
        self.AwardGraze(*position, false);
        1
    }

    pub fn CalcLaserHitbox(&mut self, center: Float3, size: Float3, origin: Float3, angle: f32, graze: bool) {
        let mut rotated = Float3::default();
        Rotate(&mut rotated, &(self.player.position - origin), -angle);
        rotated.z = 0.0;
        let local = rotated + origin;
        let half = self.player.hurtboxHalfSize;
        let dx = (local.x - center.x).abs() - size.x / 2.0 - half.x;
        let dy = (local.y - center.y).abs() - size.y / 2.0 - half.y;
        if dx <= 0.0 && dy <= 0.0 {
            if self.player.playerState == PLAYER_STATE_ALIVE {
                self.Die();
            }
        } else if graze
            && dx <= 48.0
            && dy <= 48.0
            && self.player.playerState != PLAYER_STATE_DYING
            && self.player.playerState != PLAYER_STATE_SPAWNING
        {
            let position = self.player.position;
            self.AwardGraze(position, true);
        }
    }

    pub fn AwardGraze(&mut self, position: Float3, suppressExtraItems: bool) {
        if !self.player.bombActive {
            let gaugeGain = if self.gameManager.GaugeIsExtremelyHuman() {
                3
            } else if self.gameManager.GaugeIsModeratelyHuman() {
                2
            } else {
                1
            };
            self.gameManager.grazeInStage = (self.gameManager.grazeInStage + gaugeGain).min(99999);
            self.gameManager.graze = (self.gameManager.graze + gaugeGain).min(999999);
        }
        self.gameManager.IncreaseSubrank(6);
        let score = if self.gameManager.GaugeIsModeratelyYoukai() { 4000 } else { 2000 };
        self.gameManager.AddScore(score);
        if self.player.IsYoukai() {
            self.AddToYoukaiGauge(100, false);
        }
        if (!self.gameManager.IsSoloHuman() || self.gameManager.shotType == 10)
            && self.enemyManager.bosses.iter().any(Option::is_some)
            && self.gameManager.GaugeIsExtremelyYoukai()
        {
            let kind = ITEM_TIME_APEX_AUTOCOLLECT_REQUEST;
            self.SpawnItem(position, kind, 0);
            if !suppressExtraItems && self.spellcardActive {
                self.SpawnItem(position, kind, 0);
                if !self.gameManager.IsSoloYoukai() {
                    self.SpawnItem(position, kind, 0);
                }
            }
        }
    }

    /// Boss phase changes protect a player who is not already in another state.
    pub fn GrantInvulnerability(&mut self, frames: i32) {
        if self.player.playerState == PLAYER_STATE_ALIVE {
            self.player.timer.SetCurrent(frames);
            self.player.playerState = PLAYER_STATE_INVULNERABLE;
        }
    }

    pub fn Die(&mut self) {
        self.player.playerState = PLAYER_STATE_DYING;
        self.player.timer.SetCurrent(0);
        self.player.hits += 1;
        self.gameManager.youkaiGauge = 0;
        let bombs = self.gameManager.bombsRemaining;
        if bombs >= 1 {
            let mut window = bombs * 6;
            if self.gameManager.currentTimeOrbs >= self.gameManager.lastSpellTimeOrbThreshold {
                window += 7;
            }
            window = window.min(15);
            if self.spellcardActive {
                window = (window * 2).min(30);
            }
            if matches!(self.gameManager.shotType, 0 | 4 | 5) {
                window = window * 9 / 5;
            }
            self.player.deathbombWindowFrames = window;
            let alpha = self.player.mainVm.color1.Get(COLOR_A);
            for channel in [COLOR_R, COLOR_G, COLOR_B] {
                self.player.mainVm.color2.Set(channel, 0xff);
            }
            self.player.mainVm.color2.Set(COLOR_A, alpha);
            self.player.mainVm.flag17 = true;
        } else {
            self.player.deathbombWindowFrames = 2;
        }
        self.itemManager.CancelAutoCollect();
    }

    /// Player::OnUpdate.
    pub fn Player_OnUpdate(&mut self) {
        self.player.UpdateCollisionRegions();
        self.UpdateBombState();
        if self.player.playerState == PLAYER_STATE_DYING {
            if self.UpdateDeathAndRespawn() {
                self.UpdateRespawnAnimation();
            }
        } else if self.player.playerState == PLAYER_STATE_SPAWNING {
            self.UpdateRespawnAnimation();
        }
        self.UpdateInvulnerability();
        if self.player.playerState != PLAYER_STATE_DYING && self.player.playerState != PLAYER_STATE_SPAWNING {
            self.UpdateMovementAndOptions();
        }
        let mut vm = self.player.mainVm;
        self.ExecuteScript(&mut vm);
        self.player.mainVm = vm;
        self.UpdateShots();
        self.UpdateShooting();
        self.UpdateGaugePosition();
        if self.gameManager.GaugeIsExtremelyHuman() || self.gameManager.GaugeIsExtremelyYoukai() {
            self.gameManager.AddScore(100);
        }
    }

    /// Placeholder for PlayerBomb.cpp.
    fn UpdateBombState(&mut self) {
        if self.player.bombInputLockFrames != 0 {
            self.player.bombInputLockFrames -= 1;
        }
        if self.player.bombActive {
            self.player.bombTimer += 1;
            if self.player.bombTimer >= 180 {
                self.player.bombActive = false;
                self.player.itemTimeOrbMode = 0;
            }
            return;
        }
        if self.player.input & TH_BUTTON_BOMB == 0
            || self.player.deathbombWindowFrames == 0
            || self.gameManager.bombsRemaining <= 0
            || self.player.bombInputLockFrames != 0
        {
            return;
        }
        let deathbomb = self.player.playerState == PLAYER_STATE_DYING && self.player.deathbombPending;
        let cost = if deathbomb { self.gameManager.bombsRemaining.min(2) } else { 1 };
        self.gameManager.bombsRemaining -= cost;
        self.player.bombActive = true;
        self.player.bombTimer = 0;
        self.player.bombInputLockFrames = 30;
        self.player.itemTimeOrbMode = 1;
        self.player.deathbombPending = false;
        self.player.playerState = PLAYER_STATE_INVULNERABLE;
        self.player.timer.SetCurrent(240);
        self.player.mainVm.flag17 = false;
        self.player.deathbombWindowFrames = self.player.primaryShtFile.deathbombWindowFrames;
        self.gameManager.DecreaseSubrank(200);
        self.RemoveAllBullets(1);
    }

    /// True once the player has respawned at the bottom.
    fn UpdateDeathAndRespawn(&mut self) -> bool {
        if self.player.deathbombWindowFrames != 0 {
            self.gameManager.AddTimeOrbs(-15);
            self.player.deathbombWindowFrames -= 1;
            self.player.deathbombPending = true;
            if self.player.deathbombWindowFrames == 0 {
                self.CommitDeath();
            }
            return false;
        }

        let value = self.player.timer.current as f32 / 30.0;
        self.player.mainVm.scale.y = 3.0 * value + 1.0;
        self.player.mainVm.scale.x = 1.0 - value;
        let alpha = (255.0 - self.player.timer.current as f32 * 255.0 / 30.0) as i32;
        self.player.mainVm.color1.d3dColor = ((alpha.clamp(0, 255) as u32) << 24) | 0xffffff;
        self.player.mainVm.blendMode = 1;
        self.player.currentHorizontalSpeed = 0.0;
        if self.player.timer.current < 30 {
            return false;
        }
        self.player.playerState = PLAYER_STATE_SPAWNING;
        self.player.position = Float3::new(192.0, 448.0 - 64.0, 0.2);
        self.player.timer.SetCurrent(0);
        self.player.mainVm.scale = Float2 { x: 3.0, y: 3.0 };
        let shotType = self.gameManager.shotType;
        let script = if (shotType < 4 && self.player.focusMode == PLAYER_FOCUS_MODE_UNFOCUSED) || shotType & 1 == 0 {
            0
        } else {
            5
        };
        self.SetPlayerScript(script);
        if self.gameManager.livesRemaining <= 0 {
            self.gameManager.gameOver = true;
            return false;
        }
        self.gameManager.livesRemaining -= 1;
        self.gameManager.bombsRemaining = self.player.primaryShtFile.initialBombCount as i32;
        true
    }

    fn CommitDeath(&mut self) {
        self.player.mainVm.flag17 = false;
        self.player.deathbombPending = false;
        self.gameManager.deaths += 1;
        let orbs = self.gameManager.currentTimeOrbs;
        self.gameManager.AddTimeOrbs(if orbs > 5000 { -500 } else { -orbs / 10 });
        let position = self.player.position;
        let drop = ITEM_STATE_DEATH_DROP_SPREAD;
        if self.gameManager.livesRemaining > 0 {
            if self.gameManager.power <= 16 {
                self.gameManager.SetPower(0);
            } else {
                self.gameManager.AddPower(-16);
            }
            self.SpawnItem(position, ITEM_POWER_BIG, drop);
            for _ in 0..5 {
                self.SpawnItem(position, ITEM_POWER_SMALL, drop);
            }
            if self.gameManager.bombsRemaining > 0 && matches!(self.gameManager.shotType, 2 | 8 | 9) {
                self.SpawnItem(position, ITEM_BOMB, drop);
            }
            self.itemManager.CancelAutoCollect();
        } else {
            self.gameManager.SetPower(0);
            for _ in 0..5 {
                self.SpawnItem(position, ITEM_POWER_FULL, drop);
            }
        }
        self.gameManager.DecreaseSubrank(1600);
    }

    fn UpdateRespawnAnimation(&mut self) {
        self.player.playerStateSlotCooldown = 60;
        let value = 1.0 - self.player.timer.current as f32 / 30.0;
        self.player.mainVm.scale.y = 2.0 * value + 1.0;
        self.player.mainVm.scale.x = 1.0 - value;
        self.player.mainVm.blendMode = 1;
        self.player.verticalSpeedMultiplier = 1.0;
        self.player.horizontalSpeedMultiplier = 1.0;
        let alpha = (self.player.timer.current * 0xff / 30).clamp(0, 255) as u32;
        self.player.mainVm.color1.d3dColor = (alpha << 24) | 0xffffff;
        self.player.deathbombWindowFrames = 0;
        if self.player.timer.current >= 30 {
            self.player.playerState = PLAYER_STATE_INVULNERABLE;
            self.player.mainVm.scale = Float2 { x: 1.0, y: 1.0 };
            self.player.mainVm.color1.d3dColor = 0xffffffff;
            self.player.mainVm.blendMode = 0;
            self.player.timer.SetCurrent(240);
            self.player.deathbombWindowFrames = self.player.primaryShtFile.deathbombWindowFrames;
        }
    }

    fn UpdateInvulnerability(&mut self) {
        if self.player.playerStateSlotCooldown != 0 {
            self.player.playerStateSlotCooldown -= 1;
            let position = self.player.position;
            self.player.CreateRectCancelRegion(position, 768.0, 896.0, -1, 0);
        }
        if self.player.playerState == PLAYER_STATE_INVULNERABLE {
            self.player.deathbombPending = false;
            self.player.timer.Decrement(1);
            if self.player.timer.current <= 0 {
                self.player.playerState = PLAYER_STATE_ALIVE;
                self.player.timer.SetCurrent(0);
                self.player.mainVm.color1.d3dColor = 0xffffffff;
            } else if self.player.timer.current % 8 < 2 {
                self.player.mainVm.color1.d3dColor = 0xfff02020;
            } else {
                self.player.mainVm.color1.d3dColor = 0xffffffff;
            }
        } else {
            self.player.timer.Tick();
        }
    }

    fn UpdateFocus(&mut self, focus: bool) {
        let shotType = self.gameManager.shotType;
        if focus {
            if self.player.focusMode != PLAYER_FOCUS_MODE_FOCUSED {
                if shotType <= 3 {
                    self.player.InitializeOptions(shotType);
                }
                if shotType < 4 {
                    self.SetPlayerScript(5);
                    self.player.currentHorizontalSpeed = 0.0;
                }
                self.player.focusTransitionFrames = 0;
                self.player.shootingGaugeChangeRampTimer = 0;
            } else {
                self.player.focusTransitionFrames += 1;
            }
            if self.player.focusTransitionFrames >= 7 {
                self.player.isYoukai = true;
            }
            self.player.focusMode = PLAYER_FOCUS_MODE_FOCUSED;
        } else {
            if self.player.focusMode != PLAYER_FOCUS_MODE_UNFOCUSED {
                let exiting = if shotType < 3 {
                    4
                } else if shotType == 3 {
                    2
                } else {
                    0
                };
                for option in self.player.optionStates.iter_mut().take(exiting) {
                    if option.lifecycleState != PLAYER_OPTION_INACTIVE
                        && option.lifecycleState != PLAYER_OPTION_EXITING
                    {
                        option.lifecycleState = PLAYER_OPTION_EXITING;
                        option.timer.SetCurrent(0);
                    }
                }
                if shotType == 3 {
                    // g_PlayerRoute3ExitUpdateCallbacks[2]
                    self.player.optionStates[2] = PlayerOptionState {
                        updateCallback: UpdateFacingTrailOption,
                        lifecycleState: PLAYER_OPTION_INITIALIZING,
                        optionIndex: 2,
                        ..PlayerOptionState::default()
                    };
                    self.player.positionHistory = [self.player.position; 16];
                }
                if shotType < 4 {
                    self.SetPlayerScript(0);
                    self.player.currentHorizontalSpeed = 0.0;
                }
                self.player.focusTransitionFrames = 0;
                self.player.shootingGaugeChangeRampTimer = 0;
            } else {
                self.player.focusTransitionFrames += 1;
            }
            if self.player.focusTransitionFrames >= 7 {
                self.player.isYoukai = false;
            }
            self.player.focusMode = PLAYER_FOCUS_MODE_UNFOCUSED;
        }
        if shotType >= 4 {
            self.player.isYoukai = shotType & 1 != 0;
        }
    }

    fn UpdateMovementAndOptions(&mut self) {
        let input = self.player.input;
        let held = |bits: u32| input & bits == bits;
        self.player.movementDirection = if held(TH_BUTTON_UP | TH_BUTTON_LEFT) {
            PLAYER_DIRECTION_UP_LEFT
        } else if held(TH_BUTTON_DOWN | TH_BUTTON_LEFT) {
            PLAYER_DIRECTION_DOWN_LEFT
        } else if held(TH_BUTTON_UP | TH_BUTTON_RIGHT) {
            PLAYER_DIRECTION_UP_RIGHT
        } else if held(TH_BUTTON_DOWN | TH_BUTTON_RIGHT) {
            PLAYER_DIRECTION_DOWN_RIGHT
        } else if held(TH_BUTTON_DOWN) {
            PLAYER_DIRECTION_DOWN
        } else if held(TH_BUTTON_UP) {
            PLAYER_DIRECTION_UP
        } else if held(TH_BUTTON_LEFT) {
            PLAYER_DIRECTION_LEFT
        } else if held(TH_BUTTON_RIGHT) {
            PLAYER_DIRECTION_RIGHT
        } else {
            PLAYER_DIRECTION_NONE
        };
        self.UpdateFocus(input & TH_BUTTON_FOCUS != 0);

        let (axis, diagonal) = if self.player.focusMode != PLAYER_FOCUS_MODE_UNFOCUSED {
            let sht = &self.player.secondaryShtFile;
            (sht.focusedAxisSpeed, sht.focusedDiagonalSpeed)
        } else {
            let sht = &self.player.primaryShtFile;
            (sht.normalAxisSpeed, sht.normalDiagonalSpeed)
        };
        let (mut horizontal, mut vertical) = match self.player.movementDirection {
            PLAYER_DIRECTION_RIGHT => (axis, 0.0),
            PLAYER_DIRECTION_LEFT => (-axis, 0.0),
            PLAYER_DIRECTION_UP => (0.0, -axis),
            PLAYER_DIRECTION_DOWN => (0.0, axis),
            PLAYER_DIRECTION_UP_LEFT => (-diagonal, -diagonal),
            PLAYER_DIRECTION_DOWN_LEFT => (-diagonal, diagonal),
            PLAYER_DIRECTION_UP_RIGHT => (diagonal, -diagonal),
            PLAYER_DIRECTION_DOWN_RIGHT => (diagonal, diagonal),
            _ => (0.0, 0.0),
        };
        horizontal *= self.player.horizontalSpeedMultiplier;
        vertical *= self.player.verticalSpeedMultiplier;

        // Teams switch sprites with focus; solo characters keep one set.
        let shotType = self.gameManager.shotType;
        let focusedSet = if shotType < 4 {
            self.player.focusMode != PLAYER_FOCUS_MODE_UNFOCUSED
        } else {
            shotType & 1 != 0
        };
        let base = if focusedSet { 5 } else { 0 };
        let previous = self.player.currentHorizontalSpeed;
        if horizontal < 0.0 && previous >= 0.0 {
            self.SetPlayerScript(base + 1);
        } else if horizontal == 0.0 && previous < 0.0 {
            self.SetPlayerScript(base + 2);
        }
        if horizontal > 0.0 && previous <= 0.0 {
            self.SetPlayerScript(base + 3);
        } else if horizontal == 0.0 && previous > 0.0 {
            self.SetPlayerScript(base + 4);
        }
        self.player.currentHorizontalSpeed = horizontal;

        self.player.position.x = (self.player.position.x + horizontal).clamp(8.0, 376.0);
        self.player.position.y = (self.player.position.y + vertical).clamp(16.0, 432.0);

        for index in 0..4 {
            if self.player.optionStates[index].updateCallback == 0 {
                continue;
            }
            let mut option = self.player.optionStates[index];
            self.UpdateOption(&mut option);
            self.ExecuteScript(&mut option.vm);
            option.timer.Tick();
            self.player.optionStates[index] = option;
        }

        if input & TH_BUTTON_SHOOT != 0 {
            self.StartShooting();
        }

        if self.player.focusTransitionFrames >= 30 && !self.player.bombActive {
            self.UpdateGaugeDrift();
        }

        if vertical != 0.0 || horizontal != 0.0 {
            self.player.positionHistory.copy_within(0..15, 1);
            self.player.positionHistory[0] = self.player.position;
        }
    }

    fn UpdateGaugeDrift(&mut self) {
        let mut gaugeDelta;
        if self.player.shotTimer.current >= 0 {
            if self.player.gaugeShiftDelayTimer > 0 {
                self.player.gaugeShiftDelayTimer -= 1;
                return;
            }
            let ramp = self.player.shootingGaugeChangeRampTimer;
            gaugeDelta = if ramp > 300 { 21 } else { ramp / 15 };
            if self.player.focusMode == PLAYER_FOCUS_MODE_UNFOCUSED {
                gaugeDelta = -gaugeDelta;
            }
            self.player.shootingGaugeChangeRampTimer += 1;
        } else {
            if self.player.gaugeShiftDelayTimer >= 4 {
                self.player.shootingGaugeChangeRampTimer = 0;
            }
            if self.player.gaugeShiftDelayTimer < 30 {
                self.player.gaugeShiftDelayTimer += 1;
                return;
            }
            if self.gameManager.youkaiGauge.abs() <= 9 {
                self.gameManager.youkaiGauge = 0;
                return;
            }
            let game = &self.gameManager;
            gaugeDelta = if game.GaugeIsExtremelyYoukai() {
                -5
            } else if game.GaugeIsModeratelyYoukai() {
                -3
            } else if game.youkaiGauge > 0 {
                -2
            } else if !game.GaugeIsModeratelyHuman() {
                2
            } else if !game.GaugeIsExtremelyHuman() {
                3
            } else {
                5
            };
        }
        self.AddToYoukaiGauge(gaugeDelta, false);
    }

    fn PlaceOrbit(option: &mut PlayerOptionState, start: Float3) {
        let (dx, dy, orbit) = match option.optionIndex {
            0 => (-30.0, -16.0, 0.0),
            1 => (-10.0, -32.0, ZUN_PI),
            2 => (10.0, -32.0, 0.0),
            _ => (30.0, -16.0, ZUN_PI),
        };
        option.target = start;
        option.target.x += dx;
        option.target.y += dy;
        option.orbitAngle = orbit;
    }

    fn SpinOrbit(option: &mut PlayerOptionState) {
        if option.timer.current > 12 {
            let step = match option.optionIndex {
                0 => 0.02617994,
                1 => -0.034906585,
                2 => 0.034906585,
                _ => -0.02617994,
            };
            option.orbitAngle = AddNormalizeAngle(option.orbitAngle, step);
        }
    }

    fn FaceMovement(option: &mut PlayerOptionState, direction: u8) {
        let targetAngle = match direction {
            PLAYER_DIRECTION_UP => ZUN_PI / 2.0,
            PLAYER_DIRECTION_DOWN => -ZUN_PI / 2.0,
            PLAYER_DIRECTION_LEFT => 0.0,
            PLAYER_DIRECTION_RIGHT => ZUN_PI,
            PLAYER_DIRECTION_UP_LEFT => ZUN_PI / 4.0,
            PLAYER_DIRECTION_UP_RIGHT => 3.0 * ZUN_PI / 4.0,
            PLAYER_DIRECTION_DOWN_LEFT => -ZUN_PI / 4.0,
            PLAYER_DIRECTION_DOWN_RIGHT => -3.0 * ZUN_PI / 4.0,
            _ => return,
        };
        let mut target: f32 = targetAngle;
        let mut difference = (option.facingAngle - target).abs();
        if difference > ZUN_PI {
            target += if option.facingAngle > target { ZUN_2PI } else { -ZUN_2PI };
            difference = (option.facingAngle - target).abs();
        }
        option.facingAngle = if difference > ZUN_PI / 2.0 {
            target
        } else {
            AddNormalizeAngle((target - option.facingAngle) * 0.07, option.facingAngle)
        };
    }

    fn SetOptionScript(&mut self, option: &mut PlayerOptionState, script: i32) {
        SetAndExecuteScriptIdx(
            &mut self.anmManager,
            &mut self.anmFiles,
            ANM_FILE_SLOT_PLAYER,
            &mut option.vm,
            script,
        );
        option.lifecycleState = PLAYER_OPTION_ACTIVE;
    }

    /// The option update callbacks. Initialization falls into the active state
    /// except for the homing option.
    fn UpdateOption(&mut self, option: &mut PlayerOptionState) {
        if option.lifecycleState == PLAYER_OPTION_EXITING {
            if option.updateCallback == UpdateBombAnchorOption {
                option.position = self.player.position;
                option.position.y -= 32.0;
            }
            if option.timer.current == 0 {
                option.vm.pendingInterrupt = 5;
            }
            if option.timer.current > 16 {
                option.lifecycleState = PLAYER_OPTION_INACTIVE;
                option.updateCallback = 0;
            }
            return;
        }
        let initializing = option.lifecycleState == PLAYER_OPTION_INITIALIZING;
        match option.updateCallback {
            UpdateHomingOption => {
                if initializing {
                    self.SetOptionScript(option, 18);
                    option.position = self.player.position;
                    option.position.y = (option.position.y - 96.0).max(32.0);
                    self.player.optionHomingTarget = None;
                } else {
                    self.UpdateHomingOptionActive(option);
                }
            }
            UpdateBombAnchorOption => {
                if initializing {
                    self.SetOptionScript(option, 29);
                }
                if !self.player.bombActive {
                    option.position = self.player.position;
                    option.position.y -= 32.0;
                }
            }
            UpdateOrbitingOption | UpdateModeSensitiveOrbitingOption => {
                if initializing {
                    self.SetOptionScript(option, 24);
                    Self::PlaceOrbit(option, self.player.position);
                }
                Self::SpinOrbit(option);
                let orbit = option.orbitAngle;
                option.position.FromAngleMagnitude(orbit, 8.0);
                if option.updateCallback == UpdateModeSensitiveOrbitingOption {
                    option.vm.color1.d3dColor = 0xffff8080;
                    if self.player.focusMode == PLAYER_FOCUS_MODE_UNFOCUSED {
                        option.vm.color1.d3dColor = 0xff80ffff;
                        let mut desired = *option;
                        Self::PlaceOrbit(&mut desired, self.player.position);
                        option.target = (desired.target - option.target) * 0.2 + option.target;
                    }
                }
                option.position += option.target;
                option.position.z = 0.0;
            }
            UpdateFacingTrailOption | UpdateModeSensitiveFacingOption => {
                let modeSensitive = option.updateCallback == UpdateModeSensitiveFacingOption;
                if initializing {
                    self.SetOptionScript(option, 21);
                    option.target = self.player.positionHistory[15];
                    option.orbitAngle = 0.0;
                    option.facingAngle = -ZUN_PI / 2.0;
                }
                option.orbitAngle = AddNormalizeAngle(option.orbitAngle, 0.05235988);
                let orbit = option.orbitAngle;
                option.position.FromAngleMagnitude(orbit, 8.0);
                option.target = (self.player.positionHistory[15] - option.target) * 0.05 + option.target;
                option.position += option.target;
                option.position.z = 0.0;
                if modeSensitive {
                    option.vm.color1.d3dColor = 0xffff8080;
                    if self.player.focusMode == PLAYER_FOCUS_MODE_UNFOCUSED {
                        option.vm.color1.d3dColor = 0xffffffff;
                        Self::FaceMovement(option, self.player.movementDirection);
                    }
                } else {
                    Self::FaceMovement(option, self.player.movementDirection);
                }
            }
            UpdateTwinOrbitingOption => {
                let mut base = self.player.position;
                if initializing {
                    self.SetOptionScript(option, 21);
                    option.target = base;
                    option.orbitAngle = if option.optionIndex == 1 { -ZUN_PI } else { 0.0 };
                }
                let step = if option.optionIndex == 0 {
                    base.x -= 32.0;
                    0.05235988
                } else {
                    base.x += 32.0;
                    -0.05235988
                };
                option.orbitAngle = AddNormalizeAngle(option.orbitAngle, step);
                let orbit = option.orbitAngle;
                option.position.FromAngleMagnitude(orbit, 6.0);
                option.target = (base - option.target) * 0.09 + option.target;
                option.position += option.target;
                option.position.z = 0.0;
            }
            _ => {}
        }
    }

    fn UpdateHomingOptionActive(&mut self, option: &mut PlayerOptionState) {
        let target = self
            .player
            .optionHomingTarget
            .and_then(|i| self.enemyManager.enemies.get(i))
            .and_then(Option::as_ref)
            .map(|enemy| enemy.worldPosition);
        if option.behaviorState == PLAYER_HOMING_OPTION_TRACKING_TARGET {
            if let Some(mut goal) = target {
                goal.y = (goal.y + 32.0).max(32.0);
                StepOption(option, goal);
            }
            let idle = self.player.shotTimer.current < 0 && self.player.input & TH_BUTTON_SHOOT == 0;
            if idle || target.is_none() {
                self.player.optionHomingTarget = None;
                option.vm.pendingInterrupt = 1;
                option.behaviorState = PLAYER_HOMING_OPTION_FOLLOWING_PLAYER;
            }
            return;
        }

        // UpdateOptionHomingToPlayer
        let mut goal = self.player.position;
        goal.y = (goal.y - 96.0).max(32.0);
        StepOption(option, goal);
        if self.player.shotTimer.current >= 0 && target.is_some() && option.timer.current >= 10 {
            option.vm.pendingInterrupt = 3;
            option.behaviorState = PLAYER_HOMING_OPTION_TRACKING_TARGET;
        } else {
            self.player.optionHomingTarget = None;
        }

        // Turn the sprite with the horizontal velocity.
        let velocity = option.velocity.x;
        let next = match option.behaviorState {
            PLAYER_HOMING_OPTION_FOLLOWING_PLAYER if velocity < 0.0 => Some(PLAYER_HOMING_OPTION_MOVING_LEFT),
            PLAYER_HOMING_OPTION_FOLLOWING_PLAYER if velocity > 0.0 => Some(PLAYER_HOMING_OPTION_MOVING_RIGHT),
            PLAYER_HOMING_OPTION_MOVING_LEFT if velocity > 0.0 => Some(PLAYER_HOMING_OPTION_MOVING_RIGHT),
            PLAYER_HOMING_OPTION_MOVING_RIGHT if velocity < 0.0 => Some(PLAYER_HOMING_OPTION_MOVING_LEFT),
            PLAYER_HOMING_OPTION_MOVING_LEFT | PLAYER_HOMING_OPTION_MOVING_RIGHT if velocity == 0.0 => {
                Some(PLAYER_HOMING_OPTION_FOLLOWING_PLAYER)
            }
            _ => None,
        };
        if let Some(next) = next {
            option.behaviorState = next;
            let scale = option.vm.scale.x.abs();
            option.vm.scale.x = if next == PLAYER_HOMING_OPTION_MOVING_RIGHT { -scale } else { scale };
            option.vm.pendingInterrupt = if next == PLAYER_HOMING_OPTION_FOLLOWING_PLAYER { 1 } else { 2 };
        }
    }

    pub fn StartShooting(&mut self) {
        if self.player.shotTimer.current < 0 {
            self.player.shotTimer.SetCurrent(0);
        }
    }

    fn UpdateShooting(&mut self) {
        if self.gameManager.gameplayFrameCounter < 20 || self.player.shotTimer.current < 0 {
            return;
        }
        // HasTicked
        if self.player.shotTimer.current != self.player.shotTimer.previous {
            let value = self.player.shotTimer.current;
            self.SpawnShots(value);
        }
        self.player.shotTimer.Tick();
        if self.player.shotTimer.current >= 20 {
            self.player.shotTimer.SetCurrent(-1);
        }
        if self.player.input & TH_BUTTON_SHOOT != 0 && self.player.shotTimer.current < 0 {
            self.player.shotTimer.SetCurrent(0);
        }
        if self.player.playerState == PLAYER_STATE_DYING || self.player.playerState == PLAYER_STATE_SPAWNING {
            self.player.shotTimer.SetCurrent(-1);
        }
    }

    fn SpawnShots(&mut self, value: i32) {
        let focused = self.player.focusMode != PLAYER_FOCUS_MODE_UNFOCUSED;
        let power = self.gameManager.power;
        let sht = if focused { &self.player.secondaryShtFile } else { &self.player.primaryShtFile };
        let levels = &sht.shotPowerLevels;
        let mut level = 0;
        while level + 1 < levels.len() && power >= levels[level].minimumPower {
            level += 1;
        }
        let Some(table) = levels.get(level) else {
            return;
        };
        let descriptors = table.descriptors.clone();
        let tableKey = ((u32::from(focused) << 24) | (level as u32) << 16) + 1;

        let mut entry = 0;
        for slot in 0..self.player.shots.len() {
            if self.player.shots[slot].state != PLAYER_SHOT_INACTIVE {
                continue;
            }
            loop {
                let Some(descriptor) = descriptors.get(entry).copied() else {
                    return;
                };
                let mut shot = self.player.shots[slot];
                if self.SpawnShot(&mut shot, slot, value, &descriptor, tableKey + entry as u32) {
                    shot.vm.zWriteDisabled = true;
                    shot.state = PLAYER_SHOT_ACTIVE;
                    shot.updateCallback = descriptor.updateCallback;
                    shot.drawCallback = descriptor.drawCallback;
                    shot.collisionCallback = descriptor.collisionCallback;
                    shot.extremeGaugeBehavior = descriptor.extremeGaugeBehavior;
                    self.player.shots[slot] = shot;
                    entry += 1;
                    break;
                }
                // Nothing spawned: the same slot takes the next entry.
                entry += 1;
            }
        }
    }

    fn InitializeShot(&mut self, shot: &mut PlayerShot, entry: &PlayerShotDescriptor) {
        let option = usize::try_from(entry.sourceOptionIndex - 1).ok().and_then(|i| self.player.optionStates.get(i));
        shot.position = match option {
            Some(option) => option.position,
            None => self.player.position,
        };
        shot.position.x += entry.positionOffset.x;
        shot.position.y += entry.positionOffset.y;
        shot.position.z = 0.495;
        shot.hitboxSize = Float3::new(entry.hitboxSize.x, entry.hitboxSize.y, 1.0);
        shot.angle = entry.angle;
        shot.speed = entry.speed;
        shot.velocity.x = entry.angle.cos() * entry.speed;
        shot.velocity.y = entry.angle.sin() * entry.speed;
        shot.timer.SetCurrent(0);
        shot.shotType = entry.shotType;
        shot.damage = entry.damage;
        shot.animationIndex = entry.animationIndex;
        SetAndExecuteScriptIdx(
            &mut self.anmManager,
            &mut self.anmFiles,
            ANM_FILE_SLOT_PLAYER,
            &mut shot.vm,
            i32::from(entry.animationIndex) + 10,
        );
        shot.tintInExtremeYoukai = self.gameManager.GaugeIsExtremelyYoukai() && entry.extremeGaugeBehavior > 0;
    }

    /// The spawn callbacks. True if the slot was filled.
    fn SpawnShot(
        &mut self,
        shot: &mut PlayerShot,
        slot: usize,
        value: i32,
        entry: &PlayerShotDescriptor,
        key: u32,
    ) -> bool {
        // SpawnPersistentShot: one live shot per timeline.
        if entry.spawnCallback == 4 {
            let index = usize::try_from(entry.fireFrame).unwrap_or(0).min(2);
            if self.player.bombActive {
                return false;
            }
            if let Some(live) = self.player.timelines[index].instruction {
                if self.player.persistentShotDescriptors[index] != key {
                    if let Some(old) = self.player.shots.get_mut(live) {
                        old.vm.pendingInterrupt = 1;
                    }
                    self.player.timelines[index].instruction = None;
                }
                return false;
            }
            self.player.timelines[index].timer.SetCurrent(999);
            self.player.timelines[index].instruction = Some(slot);
            shot.timelineIndex = index;
            shot.velocity.z = entry.positionOffset.x;
            shot.auxiliaryValue = entry.positionOffset.y;
            shot.trailSegmentCount = entry.fireInterval;
            self.InitializeShot(shot, entry);
            shot.positionHistory = [Float3::new(-999.0, 0.0, 0.0); 32];
            shot.position.x = -999.0;
            self.player.persistentShotDescriptors[index] = key;
            return true;
        }

        let due = entry.fireInterval > 0 && value % i32::from(entry.fireInterval) == i32::from(entry.fireFrame);
        let suppressedByBomb = matches!(entry.spawnCallback, 2 | 3 | 8) && self.player.bombActive;
        if !due || suppressedByBomb {
            return false;
        }
        self.InitializeShot(shot, entry);
        let aim = |angle: f32| AddNormalizeAngle(angle, entry.angle + ZUN_PI / 2.0);
        let newVelocity = match entry.spawnCallback {
            // SpawnHomingShot
            1 => {
                let target = self
                    .player
                    .optionHomingTarget
                    .and_then(|i| self.enemyManager.enemies.get(i))
                    .and_then(Option::as_ref)
                    .map(|enemy| enemy.position);
                target.map(|target| {
                    let angle = aim(VectorAngle(target.y - shot.position.y, target.x - shot.position.x));
                    (angle, entry.speed * 1.5)
                })
            }
            // SpawnShotAimedAtTrackedPoint
            5 => (self.player.tailPosition1.x > -100.0).then(|| {
                let to = self.player.tailPosition1;
                (aim(VectorAngle(to.y - shot.position.y, to.x - shot.position.x)), entry.speed * 1.5)
            }),
            // SpawnShotAlongPlayerAngle
            6 => Some((aim(self.player.baseShotAngle), entry.speed)),
            // SpawnRandomizedShot
            7 => Some((
                self.anmManager.rng.GetRandomF32Signed() * ZUN_PI / 48.0 - ZUN_PI / 2.0,
                entry.speed,
            )),
            // SpawnShotAlongOptionAngle
            8 => Some((
                AddNormalizeAngle(self.player.optionStates[2].facingAngle, entry.angle),
                entry.speed,
            )),
            _ => None,
        };
        if let Some((angle, magnitude)) = newVelocity {
            shot.velocity.FromAngleMagnitude(angle, magnitude);
            shot.angle = angle;
        }
        true
    }

    fn UpdateShots(&mut self) {
        for slot in 0..self.player.shots.len() {
            if self.player.shots[slot].state == PLAYER_SHOT_INACTIVE {
                continue;
            }
            let mut shot = self.player.shots[slot];
            if self.RunShotUpdate(&mut shot, slot) {
                shot.state = PLAYER_SHOT_INACTIVE;
                self.player.shots[slot] = shot;
                continue;
            }
            shot.position.x += shot.velocity.x;
            shot.position.y += shot.velocity.y;
            if shot.shotType != 4 && shot.shotType != 5 {
                let size = shot.vm.spriteSize;
                if !self.gameManager.IsWithinPlayfield(shot.position.x, shot.position.y, size.x, size.y) {
                    shot.state = PLAYER_SHOT_INACTIVE;
                }
            }
            if self.ExecuteScript(&mut shot.vm) {
                shot.state = PLAYER_SHOT_INACTIVE;
            }
            shot.timer.Tick();
            self.player.shots[slot] = shot;
        }
    }

    /// The update callbacks. True removes the shot.
    fn RunShotUpdate(&mut self, shot: &mut PlayerShot, slot: usize) -> bool {
        match shot.updateCallback {
            // UpdateHomingShot
            1 => {
                if shot.state == PLAYER_SHOT_ACTIVE {
                    let target = self.player.tailPosition0;
                    if target.x > -100.0 && shot.timer.current < 40 {
                        let mut x = target.x - shot.position.x;
                        let mut y = target.y - shot.position.y;
                        let mut magnitude = ((x * x + y * y).sqrt() / (shot.speed / 4.0)).max(1.0);
                        x = x / magnitude + shot.velocity.x;
                        y = y / magnitude + shot.velocity.y;
                        magnitude = (x * x + y * y).sqrt();
                        shot.speed = magnitude.clamp(1.0, 10.0);
                        if magnitude > 0.0 {
                            shot.velocity.x = x * shot.speed / magnitude;
                            shot.velocity.y = y * shot.speed / magnitude;
                        }
                    } else if shot.speed < 10.0 {
                        shot.speed += 1.0 / 3.0;
                        let magnitude = (shot.velocity.x * shot.velocity.x + shot.velocity.y * shot.velocity.y).sqrt();
                        if magnitude > 0.0 {
                            shot.velocity.x = shot.velocity.x * shot.speed / magnitude;
                            shot.velocity.y = shot.velocity.y * shot.speed / magnitude;
                        }
                    }
                }
                shot.angle = VectorAngle(shot.velocity.y, shot.velocity.x);
                false
            }
            // UpdateFallingShot
            3 => {
                if shot.state == PLAYER_SHOT_ACTIVE {
                    shot.velocity.y -= self.anmManager.rng.GetRandomF32InRange(0.1) + 0.27;
                }
                false
            }
            4 => self.UpdatePersistentShot(shot, slot),
            5 => self.UpdateShotTrail(shot, slot),
            _ => false,
        }
    }

    /// Follows the source as written: x is not re-read from the player here.
    fn UpdatePersistentShot(&mut self, shot: &mut PlayerShot, slot: usize) -> bool {
        let index = shot.timelineIndex.min(2);
        if self.player.timelines[index].instruction != Some(slot) && shot.vm.stopped {
            shot.vm.pendingInterrupt = 1;
        }
        if self.player.bombActive && self.player.timelines[index].timer.current > 20 {
            self.player.timelines[index].timer.SetCurrent(20);
        }
        if self.player.timelines[index].timer.current <= 0 {
            self.player.timelines[index].timer.SetCurrent(0);
            self.player.timelines[index].instruction = None;
            return true;
        }
        if self.player.timelines[index].timer.current <= 70 && shot.vm.stopped {
            shot.vm.pendingInterrupt = 1;
        }
        shot.position.x += shot.velocity.z;
        shot.position.z = 0.44;
        if self.player.playerState == PLAYER_STATE_DYING {
            return true;
        }
        shot.vm.scale.y = shot.position.y / 14.0;
        shot.hitboxSize.y = shot.position.y;
        shot.position.y /= 2.0;
        if self.player.timelines[index].timer.current < 100 {
            self.player.timelines[index].timer.Decrement(1);
        }
        self.TintLaser(shot);
        false
    }

    fn UpdateShotTrail(&mut self, shot: &mut PlayerShot, slot: usize) -> bool {
        let index = shot.timelineIndex.min(2);
        if self.player.timelines[index].instruction != Some(slot)
            || self.player.shotTimer.current < 0
            || self.player.playerState == PLAYER_STATE_DYING
            || self.player.bombActive
        {
            shot.vm.pendingInterrupt = 1;
            self.player.timelines[index].instruction = None;
            shot.updateCallback = 0;
        }
        if self.player.optionStates[0].lifecycleState == PLAYER_OPTION_INACTIVE {
            self.player.timelines[index].instruction = None;
            return true;
        }
        for i in 0..shot.trailSegmentCount.clamp(0, 16) as usize {
            let point = shot.positionHistory[i * 2];
            if point.x >= -900.0 {
                self.player.CreateRectDamageRegion(point, 16.0, 448.0, 1, 0);
            }
        }
        for i in (1..32).rev() {
            shot.positionHistory[i] = shot.positionHistory[i - 1];
            shot.positionHistory[i].y -= 1.0;
        }
        shot.positionHistory[0] = shot.position;
        shot.position = self.player.optionStates[0].position;
        shot.position.z = 0.44;
        shot.hitboxSize.y = 448.0;
        shot.position.y -= 208.0;
        self.TintLaser(shot);
        false
    }

    fn TintLaser(&self, shot: &mut PlayerShot) {
        let extreme = self.gameManager.GaugeIsExtremelyYoukai();
        shot.vm.color1.Set(COLOR_R, 0xff);
        shot.vm.color1.Set(COLOR_G, if extreme { 0xd0 } else { 0xff });
        shot.vm.color1.Set(COLOR_B, if extreme { 0xb0 } else { 0xff });
    }

    fn UpdateGaugePosition(&mut self) {
        self.player.tailPosition0 = Float3::new(-999.0, -999.0, 0.0);
        self.player.tailPosition1 = Float3::new(-999.0, -999.0, 0.0);
        self.player.enemyTrackedPositionValid = false;
    }

    /// True if the shot passes through without doing damage this frame.
    fn ApplyShotHitBehavior(&mut self, shot: &mut PlayerShot) -> bool {
        if shot.state == PLAYER_SHOT_HIT {
            if shot.timer.current % 2 != 0 || (self.spellcardActive && shot.timer.current % 4 != 0) {
                return true;
            }
            shot.damage = (shot.damage / 3).max(1);
            shot.velocity.x *= 0.88;
            shot.velocity.y *= 0.88;
        } else {
            let angle = self.anmManager.rng.GetRandomF32InRange(ZUN_PI / 2.0) - 3.0 * ZUN_PI / 4.0;
            let size = match shot.vm.scriptIndex {
                12 => 48.0,
                14 => 64.0,
                16 => 80.0,
                18 => 96.0,
                20 => 128.0,
                _ => return false,
            };
            shot.hitboxSize.x = size;
            shot.hitboxSize.y = size;
            shot.velocity.FromAngleMagnitude(angle, 6.0);
        }
        false
    }

    pub fn CalcDamageToEnemy(&mut self, position: Float3, size: Float3, hitAccumulator: &mut i32) -> i32 {
        let mut damage: i32 = 0;
        for slot in 0..self.player.shots.len() {
            let mut shot = self.player.shots[slot];
            if shot.state == PLAYER_SHOT_INACTIVE || (shot.state != PLAYER_SHOT_ACTIVE && shot.shotType != 3) {
                continue;
            }
            if (shot.position.x - position.x).abs() > (shot.hitboxSize.x + size.x) * 0.5
                || (shot.position.y - position.y).abs() > (shot.hitboxSize.y + size.y) * 0.5
            {
                continue;
            }
            let laser = shot.shotType == 4 || shot.shotType == 5;
            if laser && shot.timer.current % 2 != 0 {
                continue;
            }
            if shot.collisionCallback == 1 && self.ApplyShotHitBehavior(&mut shot) {
                self.player.shots[slot] = shot;
                continue;
            }
            let own = i32::from(shot.damage);
            damage += if self.player.bombActive { (own / 5).max(1) } else { own };

            let threshold = self.player.damageAccumulatorThreshold.max(1);
            while *hitAccumulator >= threshold {
                if self.gameManager.GaugeIsExtremelyHuman() && shot.extremeGaugeBehavior < 0 {
                    self.SpawnItem(shot.position, ITEM_TIME, ITEM_STATE_TIME_RISING);
                }
                *hitAccumulator -= threshold;
            }

            if !laser && shot.shotType != 6 {
                if shot.state == PLAYER_SHOT_ACTIVE {
                    let rotation = shot.vm.rotation.z;
                    SetAndExecuteScriptIdx(
                        &mut self.anmManager,
                        &mut self.anmFiles,
                        ANM_FILE_SLOT_PLAYER,
                        &mut shot.vm,
                        i32::from(shot.animationIndex) + 11,
                    );
                    shot.vm.rotation.z = rotation;
                    shot.position.z = 0.1;
                }
                shot.state = PLAYER_SHOT_HIT;
                if shot.shotType != 3 {
                    shot.velocity.x /= 8.0;
                    shot.velocity.y /= 8.0;
                }
            }
            self.player.shots[slot] = shot;
        }
        *hitAccumulator += damage.min(50);

        for region in &mut self.player.damageRegions {
            if !region.active || region.lifetime % region.collisionInterval.max(1) != 0 {
                continue;
            }
            let dx = position.x - region.center.x;
            let dy = position.y - region.center.y;
            let touches = if region.radius != 0.0 {
                dx * dx + dy * dy <= region.radius * region.radius
            } else if region.angle == 0.0 {
                dx.abs() <= (region.size.x + size.x) / 2.0 && dy.abs() <= (region.size.y + size.y) / 2.0
            } else {
                let mut rotated = Float3::default();
                Rotate(&mut rotated, &Float3::new(dx, dy, 0.0), -region.angle);
                rotated.x.abs() <= (region.size.x + size.x) / 2.0 && rotated.y.abs() <= (region.size.y + size.y) / 2.0
            };
            if !touches {
                continue;
            }
            damage += region.damage;
            region.hitAccumulator += region.damage;
            if region.hitCap > 0 && region.hitCap <= region.hitAccumulator {
                region.damage = 0;
                damage -= region.hitAccumulator - region.hitCap;
            }
        }

        if self.gameManager.GaugeIsExtremelyYoukai() && damage != 0 {
            damage = damage * 106 / 100;
        }
        damage
    }

    /// OnDrawHighPrio: shots, the player and the options.
    pub fn Player_OnDrawHighPrio(&self, list: &mut DrawList) {
        self.DrawShots(list, PLAYER_SHOT_ACTIVE);
        if !self.gameManager.gameOver {
            let mut vm = self.player.mainVm;
            vm.pos = self.player.position;
            self.DrawVm(list, vm);
        }
        for option in &self.player.optionStates {
            if option.updateCallback != 0 {
                let mut vm = option.vm;
                vm.pos = option.position;
                self.DrawVm(list, vm);
            }
        }
    }

    /// DrawActiveShots and DrawHitShots.
    pub fn DrawShots(&self, list: &mut DrawList, state: i16) {
        for shot in self.player.shots.iter().filter(|shot| shot.state == state) {
            let mut vm = shot.vm;
            if vm.r#type != 0 {
                vm.rotation.z = shot.angle;
            }
            vm.pos = shot.position;
            if shot.tintInExtremeYoukai {
                vm.color1.Set(COLOR_R, 0xff);
                vm.color1.Set(COLOR_G, 0x40);
                vm.color1.Set(COLOR_B, 0x40);
            }
            self.DrawVm(list, vm);

            // DrawShotTrail
            if state == PLAYER_SHOT_ACTIVE && shot.drawCallback == 1 {
                let count = i32::from(shot.trailSegmentCount.clamp(0, 16));
                let alpha = i32::from(vm.color1.Get(COLOR_A)) * 3 / 4;
                for i in (0..count * 2).step_by(2) {
                    let point = shot.positionHistory[i as usize];
                    if point.x == -999.0 {
                        break;
                    }
                    let mut trail = vm;
                    trail.pos = point;
                    if i != 0 {
                        trail.color1.Set(COLOR_A, (alpha - (alpha / 2) * i / count.max(1)).clamp(0, 255) as u8);
                    }
                    self.DrawVm(list, trail);
                }
            }
        }
    }
}

/// Shared by UpdateOptionHomingToPlayer and UpdateOptionHomingToTarget.
fn StepOption(option: &mut PlayerOptionState, goal: Float3) {
    let delta = (goal - option.position) * (1.0 / 16.0);
    option.velocity += (delta - option.velocity) * 0.2;
    option.position += option.velocity;
    if option.velocity.x.abs() < 0.05 {
        option.velocity.x = 0.0;
    }
}
