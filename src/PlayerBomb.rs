//! The player's bombs (PlayerBomb.cpp and Player::UpdateBombState).
//!
//! Damage, cancel areas, timing and the bomb sprites are ported. Effects,
//! screen shakes and sounds are not; the background tint and the screen
//! flashes are drawn as flat rectangles. The dissolve bomb (spell practice
//! only) is not ported. The two barrier bombs are effects in the original: here
//! their start angle is assumed to be the spawn velocity's x.

use crate::th08::{DrawList, Globals, SetAndExecuteScriptIdx, ANM_FILE_SLOT_PLAYER, ARCADE_LEFT, ARCADE_TOP, TEXTURE_NONE};
use crate::AnmManager::AnmVm;
use crate::Float3::Float3;
use crate::Global::AddNormalizeAngle;
use crate::Player::{PLAYER_STATE_DYING, PLAYER_STATE_INVULNERABLE, TH_BUTTON_BOMB};
use crate::Supervisor::{framerateMultiplier, ZunTimer};
use crate::ZunMath::{VectorAngle, ZUN_2PI, ZUN_PI};

const INACTIVE: i32 = 0;
const ACTIVE: i32 = 1;
const FINISHING: i32 = 2;

const FantasyOrbBomb: u8 = 0;
const FantasySealBlinkDeathbomb: u8 = 1;
const QuadrupleBarrierBomb: u8 = 2;
const EternalNightQuadrupleBarrierDeathbomb: u8 = 3;
const MasterSparkBomb: u8 = 4;
const FinalSparkDeathbomb: u8 = 5;
const ArtfulSacrificeBomb: u8 = 6;
const ReturnInanimatenessDeathbomb: u8 = 7;
const KillingDollBomb: u8 = 8;
const NightMistPhantomKillerDeathbomb: u8 = 9;
const RedNightlessCastleBomb: u8 = 10;
const ScarletDevilDeathbomb: u8 = 11;
const SlashOfPresentWorldBomb: u8 = 12;
const SlashOfFutureEternityDeathbomb: u8 = 13;
const GhastlyDreamBomb: u8 = 14;
const EternalSleepInDreamlandDeathbomb: u8 = 15;

/// Per shot type: unfocused, focused, unfocused deathbomb, focused deathbomb.
const g_PlayerBombCallbacksByShotType: [[u8; 4]; 12] = [
    [0, 2, 1, 3],
    [4, 6, 5, 7],
    [8, 10, 9, 11],
    [12, 14, 13, 15],
    [0, 0, 1, 1],
    [2, 2, 3, 3],
    [4, 4, 5, 5],
    [6, 6, 7, 7],
    [8, 8, 9, 9],
    [10, 10, 11, 11],
    [12, 12, 13, 13],
    [14, 14, 15, 15],
];

#[derive(Clone, Copy, Default)]
pub struct PlayerBombWorkItem {
    pub state: i32,
    pub stateTimer: i32,
    pub motionStep: f32,
    pub speed: f32,
    pub angle: f32,
    pub position: Float3,
    pub pathPoints: [Float3; 2],
    pub motion: Float3,
    pub auxiliaryMotion: Float3,
    pub timer: ZunTimer,
    pub vms: [AnmVm; 5],
    pub cancelRegion: Option<usize>,
    pub damageRegion: Option<usize>,
}

#[derive(Clone, Copy, Default)]
pub struct BarrierEffect {
    pub rotating: bool,
    pub slotIndex: i32,
    pub angle: f32,
    pub radius: f32,
    pub shapeThickness: f32,
    pub center: Float3,
    pub timer: ZunTimer,
}

#[derive(Default)]
pub struct PlayerBombState {
    pub isInUse: bool,
    pub callbackVariant: usize,
    pub callback: u8,
    pub duration: i32,
    pub secondaryWorkCursor: usize,
    pub timer: ZunTimer,
    pub workItems: Vec<PlayerBombWorkItem>,
    pub barriers: Vec<BarrierEffect>,
}

impl PlayerBombState {
    pub fn Initialize(&mut self) {
        *self = PlayerBombState::default();
        self.workItems = vec![PlayerBombWorkItem::default(); 128];
    }
}

fn Polar(angle: f32, magnitude: f32) -> Float3 {
    let mut result = Float3::default();
    result.FromAngleMagnitude(angle, magnitude);
    result
}

/// 1 - (1 - t)^2
fn EaseOut(t: f32) -> f32 {
    1.0 - (1.0 - t) * (1.0 - t)
}

/// A flat rectangle in playfield coordinates.
fn FillRect(list: &mut DrawList, center: Float3, width: f32, height: f32, angle: f32, color: [f32; 4]) {
    let (sine, cosine) = angle.sin_cos();
    let pos = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(cx, cy): (f32, f32)| {
        let x = cx * width;
        let y = cy * height;
        [
            center.x + x * cosine - y * sine + ARCADE_LEFT,
            center.y + x * sine + y * cosine + ARCADE_TOP,
        ]
    });
    list.Push(TEXTURE_NONE, 0, pos, [[0.0; 2]; 4], color);
}

fn FillPlayfield(list: &mut DrawList, rgb: u32, alpha: f32) {
    let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    FillRect(
        list,
        Float3::new(192.0, 224.0, 0.0),
        384.0,
        448.0,
        0.0,
        [channel(16), channel(8), channel(0), alpha.clamp(0.0, 1.0)],
    );
}

impl Globals {
    pub fn UpdateBombState(&mut self) {
        self.UpdateBarrierEffects();
        if self.player.bombInputLockFrames != 0 {
            self.player.bombInputLockFrames -= 1;
        }
        if self.player.bombState.isInUse {
            let mut bomb = std::mem::take(&mut self.player.bombState);
            if bomb.timer.current >= bomb.duration {
                bomb.isInUse = false;
                self.SetSpeedMultipliers(1.0);
            } else {
                self.RunBombCallback(&mut bomb);
                bomb.timer.Tick();
            }
            let amount = if bomb.callbackVariant & 1 != 0 { 26000 } else { -26000 } / bomb.duration.max(1);
            self.player.bombState = bomb;
            self.AddToYoukaiGauge(amount, true);
            return;
        }

        if self.player.input & TH_BUTTON_BOMB == 0
            || self.player.deathbombWindowFrames == 0
            || self.gameManager.bombsRemaining <= 0
            || self.player.bombInputLockFrames != 0
            || self.gui.IsDialoguePresent()
        {
            self.player.itemTimeOrbMode = 0;
            return;
        }

        let lastSpell = self.player.deathbombPending && self.player.playerState == PLAYER_STATE_DYING;
        let mut variant = usize::from(self.player.focusMode == 1);
        if lastSpell {
            variant = 1 - variant + 2;
        }
        let cost = if lastSpell { self.gameManager.bombsRemaining.min(2) } else { 1 };
        self.gameManager.bombsRemaining -= cost;
        self.player.mainVm.flag17 = false;
        self.player.deathbombPending = false;
        self.player.itemTimeOrbMode = 1;

        let shotType = self.gameManager.shotType.clamp(0, 11) as usize;
        let mut bomb = std::mem::take(&mut self.player.bombState);
        bomb.isInUse = true;
        bomb.callbackVariant = variant;
        bomb.callback = g_PlayerBombCallbacksByShotType[shotType][variant];
        bomb.timer.SetCurrent(0);
        bomb.duration = 999;
        self.RunBombCallback(&mut bomb);
        bomb.timer.Tick();
        self.player.bombState = bomb;

        self.gameManager.DecreaseSubrank(200);
        self.player.deathbombWindowFrames =
            (self.player.deathbombWindowFrames + 6).min(self.player.primaryShtFile.deathbombWindowFrames);
    }

    fn RunBombCallback(&mut self, bomb: &mut PlayerBombState) {
        if bomb.workItems.len() < 128 {
            return;
        }
        match bomb.callback {
            FantasyOrbBomb => self.UpdateFantasyOrbBomb(bomb),
            FantasySealBlinkDeathbomb => self.UpdateFantasySealBlinkDeathbomb(bomb),
            QuadrupleBarrierBomb | EternalNightQuadrupleBarrierDeathbomb => self.UpdateQuadrupleBarrierBomb(bomb),
            MasterSparkBomb | FinalSparkDeathbomb => self.UpdateMasterSparkBomb(bomb),
            ArtfulSacrificeBomb | ReturnInanimatenessDeathbomb => self.UpdateArtfulSacrificeBomb(bomb),
            KillingDollBomb | NightMistPhantomKillerDeathbomb => self.UpdateKillingDollBomb(bomb),
            RedNightlessCastleBomb | ScarletDevilDeathbomb => self.UpdateRedNightlessCastleBomb(bomb),
            SlashOfPresentWorldBomb | SlashOfFutureEternityDeathbomb => self.UpdateSlashBomb(bomb),
            GhastlyDreamBomb | EternalSleepInDreamlandDeathbomb => self.UpdateGhastlyDreamBomb(bomb),
            _ => {}
        }
    }

    /// The setup shared by all bombs.
    fn BeginBombSpell(&mut self, bomb: &mut PlayerBombState, duration: i32, invulnerability: i32) {
        bomb.duration = duration;
        self.player.timer.SetCurrent(invulnerability);
        self.player.playerState = PLAYER_STATE_INVULNERABLE;
        for item in &mut bomb.workItems {
            item.state = INACTIVE;
        }
        self.AutoCollectAllItems();
    }

    fn SetSpeedMultipliers(&mut self, multiplier: f32) {
        self.player.verticalSpeedMultiplier = multiplier;
        self.player.horizontalSpeedMultiplier = multiplier;
    }

    fn SetBombScript(&mut self, vm: &mut AnmVm, script: i32) {
        SetAndExecuteScriptIdx(&mut self.anmManager, &mut self.anmFiles, ANM_FILE_SLOT_PLAYER, vm, script);
    }

    fn MoveRegions(&mut self, item: &PlayerBombWorkItem) {
        if let Some(region) = item.cancelRegion.and_then(|i| self.player.cancelRegions.get_mut(i)) {
            region.center.x = item.position.x;
            region.center.y = item.position.y;
        }
        if let Some(region) = item.damageRegion.and_then(|i| self.player.damageRegions.get_mut(i)) {
            region.center.x = item.position.x;
            region.center.y = item.position.y;
        }
    }

    fn DeactivateRegions(&mut self, item: &PlayerBombWorkItem) {
        if let Some(region) = item.cancelRegion.and_then(|i| self.player.cancelRegions.get_mut(i)) {
            region.active = false;
        }
        if let Some(region) = item.damageRegion.and_then(|i| self.player.damageRegions.get_mut(i)) {
            region.active = false;
        }
    }

    /// Circle damage with a collision interval and hit cap.
    fn CircleDamage(&mut self, center: Float3, radius: f32, growth: f32, damage: i32, lifetime: i32, interval: i32, hitCap: i32) -> usize {
        let index = self.player.CreateCircleDamageRegion(center, radius, growth, damage, lifetime);
        let region = &mut self.player.damageRegions[index];
        region.collisionInterval = interval;
        region.hitCap = hitCap;
        index
    }

    fn RectDamage(&mut self, center: Float3, width: f32, height: f32, damage: i32, lifetime: i32, interval: i32) {
        let index = self.player.CreateRectDamageRegion(center, width, height, damage, lifetime);
        self.player.damageRegions[index].collisionInterval = interval;
    }

    // Reimu: 16 orbs that spiral out and then seek.
    fn SpawnOrbs(&mut self, bomb: &mut PlayerBombState) {
        let position = self.player.position;
        for (i, item) in bomb.workItems.iter_mut().take(16).enumerate() {
            self.SetBombScript(&mut item.vms[0], 19);
            item.angle = -ZUN_PI + i as f32 * (ZUN_PI / 8.0);
            item.position = position;
            item.pathPoints[0] = position;
            item.motionStep = 0.0;
            item.state = ACTIVE;
            item.cancelRegion = Some(self.player.CreateCircleCancelRegion(position, 96.0, 0.0, 200, 6));
            item.damageRegion = Some(self.CircleDamage(position, 64.0, 0.0, 5, 200, 2, 200));
        }
    }

    fn UpdateFantasyOrbBomb(&mut self, bomb: &mut PlayerBombState) {
        if bomb.timer.JustReached(0) {
            self.BeginBombSpell(bomb, 200, 260);
            self.SpawnOrbs(bomb);
        }
        let ticked = bomb.timer.current != bomb.timer.previous;
        let time = bomb.timer.current;

        if time < 40 {
            for (i, item) in bomb.workItems.iter_mut().take(16).enumerate() {
                let turn = if i & 1 != 0 { 0.05235988 } else { -0.05235988 };
                item.angle = AddNormalizeAngle(item.angle, turn);
                let previousPosition = item.position;
                item.position.x = item.angle.sin() * item.motionStep + item.pathPoints[0].x;
                item.position.y = item.angle.cos() * item.motionStep + item.pathPoints[0].y;
                item.motionStep += 3.2;
                item.motion = item.position - previousPosition;
            }
        } else {
            if time == 40 {
                for item in bomb.workItems.iter_mut().take(16) {
                    item.speed = (item.motion.x * item.motion.x + item.motion.y * item.motion.y).sqrt();
                    // The arguments are swapped in the original.
                    item.angle = VectorAngle(item.motion.x, item.motion.y);
                    item.stateTimer = 0;
                    item.motionStep = 8.0;
                }
            }
            for item in bomb.workItems.iter_mut().take(16) {
                if item.state == INACTIVE {
                    continue;
                }
                if item.state == ACTIVE && ticked {
                    let target = if self.player.tailPosition0.x > -100.0 {
                        self.player.tailPosition0
                    } else {
                        self.player.position
                    };
                    let mut xDelta = target.x - item.position.x;
                    let mut yDelta = target.y - item.position.y;
                    let mut speed = (xDelta * xDelta + yDelta * yDelta).sqrt() / (item.motionStep / 8.0);
                    speed = speed.max(1.0);
                    xDelta = xDelta / speed + item.motion.x;
                    yDelta = yDelta / speed + item.motion.y;
                    speed = (xDelta * xDelta + yDelta * yDelta).sqrt();
                    item.motionStep = speed.min(10.0).max(1.0);
                    if speed > 0.0 {
                        item.motion.x = xDelta * item.motionStep / speed;
                        item.motion.y = yDelta * item.motionStep / speed;
                    }
                    self.player.CreateCircleCancelRegion(item.position, 128.0, 0.0, 0, 6);
                    let spent = item
                        .damageRegion
                        .and_then(|i| self.player.damageRegions.get(i))
                        .is_some_and(|region| region.hitAccumulator >= region.hitCap);
                    if spent || time >= bomb.duration - 30 {
                        self.DeactivateRegions(item);
                        let position = self.player.position;
                        self.player.CreateCircleCancelRegion(position, 64.0, 4.2666669, 30, 6);
                        self.CircleDamage(item.position, 64.0, 12.8, 500, 12, 4, 0);
                        item.state = FINISHING;
                        item.vms[0].pendingInterrupt = 1;
                    }
                }
                item.position.x += framerateMultiplier * item.motion.x;
                item.position.y += framerateMultiplier * item.motion.y;
            }
        }

        for item in bomb.workItems.iter_mut().take(16) {
            if item.state == INACTIVE {
                continue;
            }
            if item.state == ACTIVE {
                self.MoveRegions(item);
            } else if ticked {
                item.stateTimer += 1;
                if item.stateTimer >= 30 {
                    item.state = INACTIVE;
                }
            }
            self.ExecuteScript(&mut item.vms[0]);
        }
    }

    fn UpdateFantasySealBlinkDeathbomb(&mut self, bomb: &mut PlayerBombState) {
        if bomb.timer.JustReached(0) {
            self.BeginBombSpell(bomb, 200, 260);
            self.SpawnOrbs(bomb);
            bomb.secondaryWorkCursor = 0;
        }
        let time = bomb.timer.current;
        let duration = bomb.duration;
        for (i, item) in bomb.workItems.iter_mut().take(16).enumerate() {
            if item.state == ACTIVE {
                let turn = if i & 1 != 0 { 0.05235988 } else { -0.05235988 };
                item.angle = AddNormalizeAngle(item.angle, turn);
                let previousPosition = item.position;
                item.position.x = item.angle.sin() * item.motionStep + item.pathPoints[0].x;
                item.position.y = item.angle.cos() * item.motionStep + item.pathPoints[0].y;
                if time < 40 {
                    item.motionStep += if i & 1 != 0 { 1.2 } else { 2.4 };
                }
                item.motion = item.position - previousPosition;
                if time >= duration - 40 - i as i32 {
                    self.DeactivateRegions(item);
                    let position = self.player.position;
                    self.player.CreateCircleCancelRegion(position, 64.0, 4.2666669, 30, 6);
                    self.CircleDamage(item.position, 64.0, 8.5333338, 25, 15, 5, 50);
                    item.state = FINISHING;
                    item.vms[0].pendingInterrupt = 1;
                }
                self.MoveRegions(item);
            }
            self.ExecuteScript(&mut item.vms[0]);
        }

        if time < 40 {
            return;
        }
        if time % 20 == 0 {
            let spawnPosition = if self.player.tailPosition0.x > -100.0 {
                self.player.tailPosition0
            } else {
                let x = self.anmManager.rng.GetRandomF32InRange(320.0) + 32.0;
                let y = self.anmManager.rng.GetRandomF32InRange(384.0) + 32.0;
                Float3::new(x, y, 0.0)
            };
            let item = &mut bomb.workItems[bomb.secondaryWorkCursor + 16];
            self.SetBombScript(&mut item.vms[0], 20);
            bomb.secondaryWorkCursor = 1;
            item.state = ACTIVE;
            item.position = spawnPosition;
            item.cancelRegion =
                Some(self.player.CreateCircleCancelRegion(spawnPosition, 64.0, 4.2666669, 30, 6));
            item.damageRegion = Some(self.CircleDamage(spawnPosition, 64.0, 8.5333338, 400, 15, 2, 0));
        }
        for item in bomb.workItems.iter_mut().skip(16) {
            if item.state == INACTIVE {
                continue;
            }
            self.MoveRegions(item);
            if self.ExecuteScript(&mut item.vms[0]) {
                item.state = INACTIVE;
            }
        }
    }

    // Yukari: four barriers.
    fn UpdateQuadrupleBarrierBomb(&mut self, bomb: &mut PlayerBombState) {
        let rotating = bomb.callback == EternalNightQuadrupleBarrierDeathbomb;
        if bomb.timer.JustReached(0) {
            if rotating {
                self.BeginBombSpell(bomb, 250, 300);
                self.SetBombScript(&mut bomb.workItems[0].vms[0], 21);
                self.SetBombScript(&mut bomb.workItems[0].vms[1], 22);
            } else {
                self.BeginBombSpell(bomb, 150, 200);
            }
            bomb.workItems[0].position = self.player.position;
        }
        let angles = [ZUN_PI / 4.0, ZUN_PI * 3.0 / 8.0, ZUN_PI / 2.0, 1.963495];
        for (i, &angle) in angles.iter().enumerate() {
            if !bomb.timer.JustReached(10 * i as i32) {
                continue;
            }
            let position = self.player.position;
            // Lifetime of the cancel circle differs between the two bombs.
            let lifetime = if rotating && i != 1 { 100 } else { 40 };
            self.player.CreateCircleCancelRegion(position, 100.0, 1.0, lifetime, 6);
            self.CircleDamage(position, 100.0, 1.0, 70, 40, 5, 0);
            bomb.barriers.push(BarrierEffect {
                rotating,
                slotIndex: 4 + i as i32,
                angle,
                radius: 0.0,
                shapeThickness: 4.0,
                center: position,
                timer: ZunTimer::default(),
            });
        }
        if rotating {
            self.ExecuteScript(&mut bomb.workItems[0].vms[0]);
            self.ExecuteScript(&mut bomb.workItems[0].vms[1]);
        }
    }

    /// UpdateBarrierRadialEffect and UpdateRotatingBarrierRadialEffect. They
    /// keep running after the bomb itself has ended.
    fn UpdateBarrierEffects(&mut self) {
        for index in 0..self.player.bombState.barriers.len() {
            let mut effect = self.player.bombState.barriers[index];
            let limit = if effect.rotating { 50 } else { 40 };
            if effect.rotating {
                let turn = if effect.slotIndex & 1 != 0 { 0.03926991 } else { -0.03926991 };
                effect.angle = AddNormalizeAngle(effect.angle, turn);
            }
            let time = effect.timer.current;
            if time < limit {
                let interp = 1.0 - time as f32 / limit as f32;
                let offset = if effect.rotating { (effect.slotIndex - 4) as f32 * 32.0 } else { 0.0 };
                effect.shapeThickness = 88.0 - time as f32 * 80.0 / limit as f32;
                effect.radius = offset + 192.0 - (offset + 384.0) * interp * interp;
            } else if time == limit {
                let mut angle = effect.angle + ZUN_PI / 4.0;
                let radius = effect.radius * 0.7071067;
                let (damageLifetime, interval, cancelLifetime) =
                    if effect.rotating { (100, 2, 150) } else { (70, 4, 100) };
                for _ in 0..4 {
                    if angle >= ZUN_PI {
                        angle -= ZUN_2PI;
                    }
                    let position = Polar(angle, radius) + effect.center;
                    let damage = self.player.CreateRectDamageRegion(
                        position,
                        radius * 8.0,
                        effect.shapeThickness * 4.0,
                        60,
                        damageLifetime,
                    );
                    let turned = AddNormalizeAngle(angle, ZUN_PI / 2.0);
                    self.player.damageRegions[damage].collisionInterval = interval;
                    self.player.damageRegions[damage].angle = turned;
                    angle = turned;
                    let cancel = self.player.CreateRectCancelRegion(
                        position,
                        radius * 4.0,
                        effect.shapeThickness * 4.0,
                        6,
                        cancelLifetime,
                    );
                    self.player.cancelRegions[cancel].angle = turned;
                }
            }
            effect.timer.Tick();
            self.player.bombState.barriers[index] = effect;
        }
        self.player.bombState.barriers.retain(|effect| effect.timer.current < 120);
    }

    // Marisa: the sparks.
    fn UpdateMasterSparkBomb(&mut self, bomb: &mut PlayerBombState) {
        let finalSpark = bomb.callback == FinalSparkDeathbomb;
        if bomb.timer.JustReached(0) {
            let (duration, invulnerability, firstScript) = if finalSpark { (350, 380, 35) } else { (300, 350, 30) };
            self.BeginBombSpell(bomb, duration, invulnerability);
            bomb.workItems[0].position = self.player.position;
            for n in 0..5 {
                self.SetBombScript(&mut bomb.workItems[0].vms[n], firstScript + n as i32);
            }
            self.SetSpeedMultipliers(0.2);
        }
        if bomb.timer.current % 4 != 0 {
            let mut position = self.player.position;
            position.x = 192.0;
            position.y /= 2.0;
            self.player.CreateRectCancelRegion(position, 384.0, position.y * 2.0, 6, 0);
            position = self.player.position;
            position.y /= 2.0;
            self.RectDamage(position, 128.0, position.y * 2.0, 12, 0, 1);
            position.x = 192.0;
            self.RectDamage(position, 384.0, position.y * 2.0, if finalSpark { 7 } else { 6 }, 0, 1);
        }
        for vm in &mut bomb.workItems[0].vms {
            if vm.scriptIndex >= 0 {
                self.ExecuteScript(vm);
            }
        }
    }

    // Alice: the doll flies to the middle and bursts.
    fn UpdateArtfulSacrificeBomb(&mut self, bomb: &mut PlayerBombState) {
        let returning = bomb.callback == ReturnInanimatenessDeathbomb;
        if bomb.timer.JustReached(0) {
            if returning {
                self.BeginBombSpell(bomb, 230, 280);
                bomb.workItems[0].position = self.player.position;
            } else {
                self.BeginBombSpell(bomb, 210, 250);
                bomb.workItems[0].position = self.player.optionStates[0].position;
            }
        }
        let time = bomb.timer.current;
        let target = Float3::new(192.0, 224.0, 0.0);
        if time < 60 {
            let interp = time as f32 / 60.0;
            let start = bomb.workItems[0].position;
            let option = &mut self.player.optionStates[0];
            option.position = (target - start) * (interp * interp) + start;
            option.vm.rotation.z += -0.31415927;
            let position = option.position;
            self.player.CreateCircleCancelRegion(position, 32.0, 0.0, 0, 6);
            self.player.CreateCircleDamageRegion(position, 32.0, 0.0, 40, 0);
            return;
        }
        let option = &mut self.player.optionStates[0];
        option.vm.rotation.z = 0.0;
        option.position.x = 192.0;
        option.position.y = 224.0;
        let fadeFrame = if returning { 128 } else { 150 };
        if time >= fadeFrame {
            option.vm.color1.Set(3, 0);
        }
        let position = option.position;
        if bomb.timer.JustReached(if returning { 120 } else { 90 }) {
            self.player.CreateCircleCancelRegion(position, 1.0, 5.0, 110, 6);
            self.CircleDamage(position, 1.0, 5.0, 70, 110, 5, 0);
        }
        if bomb.timer.JustReached(if returning { 229 } else { 209 }) {
            let option = &mut self.player.optionStates[0];
            option.lifecycleState = 1;
            option.timer.SetCurrent(0);
        }
    }

    // Sakuya: rings of knives that stop, aim and fly.
    fn UpdateKillingDollBomb(&mut self, bomb: &mut PlayerBombState) {
        let nightMist = bomb.callback == NightMistPhantomKillerDeathbomb;
        let (count, half, end) = if nightMist { (128, 64, 148) } else { (96, 48, 116) };
        if bomb.timer.JustReached(0) {
            if nightMist {
                self.BeginBombSpell(bomb, 320, 350);
            } else {
                self.BeginBombSpell(bomb, 250, 290);
            }
            self.SetSpeedMultipliers(0.5);
        }

        if bomb.timer.current >= 20 && bomb.timer.current < end {
            for i in 0..count {
                if !bomb.timer.JustReached(2 * (i % half) as i32 + 20) {
                    continue;
                }
                let item = &mut bomb.workItems[i];
                // The original leaves the whole update here.
                if item.state != INACTIVE {
                    return;
                }
                item.state = ACTIVE;
                item.vms[0].pos = Float3::default();
                item.vms[0].pos2 = Float3::default();
                self.SetBombScript(&mut item.vms[0], if nightMist { 20 } else { 22 });
                let mut angle = i as f32 * ZUN_2PI / count as f32 - ZUN_PI;
                if nightMist {
                    angle = AddNormalizeAngle(angle, 0.0);
                }
                item.angle = angle;
                item.speed = self.anmManager.rng.GetRandomF32InRange(1.0) + 0.5;
                item.motionStep = self.anmManager.rng.GetRandomF32InRange(0.1) + 0.03;
                // A range of 1 always yields 0, so every knife turns one way.
                item.auxiliaryMotion.x = if self.anmManager.rng.GetRandomU16InRange(1) != 0 {
                    0.15707964
                } else {
                    -0.15707964
                };
                item.motion = Float3::new(angle.cos() * 24.0, angle.sin() * 24.0, 0.0);
                item.position = self.player.position + item.motion;
                item.timer.SetCurrent(0);
                item.cancelRegion =
                    Some(self.player.CreateCircleCancelRegion(item.position, 32.0, 0.0, 500, 6));
                let damage = if nightMist { 30 } else { 20 };
                item.damageRegion =
                    Some(self.player.CreateCircleDamageRegion(item.position, 32.0, 0.0, damage, 500));
            }
        }

        for (i, item) in bomb.workItems.iter_mut().enumerate().take(count) {
            if item.state == INACTIVE {
                continue;
            }
            if item.timer.current < 30 || item.timer.current >= 70 {
                if item.timer.JustReached(70) {
                    let target = self.player.tailPosition0;
                    if target.x > -100.0 {
                        let aim = VectorAngle(target.y - item.position.y, target.x - item.position.x);
                        item.angle = AddNormalizeAngle(aim, 0.0);
                    }
                    item.speed = 14.0;
                }
                item.speed += item.motionStep;
                item.motion.x = item.angle.cos() * item.speed;
                item.motion.y = item.angle.sin() * item.speed;
            } else {
                item.angle = AddNormalizeAngle(item.angle, item.auxiliaryMotion.x);
                item.motion.x = 0.0;
                item.motion.y = 0.0;
            }

            if let Some(damage) = item.damageRegion {
                self.MoveRegions(item);
                let hit = self.player.damageRegions.get(damage).is_some_and(|region| region.hitAccumulator > 0);
                if item.timer.current >= 120 || hit {
                    if hit && item.timer.current < 120 && (!nightMist || i % 3 == 0) {
                        self.SetBombScript(&mut item.vms[0], if nightMist { 21 } else { 23 });
                    }
                    self.DeactivateRegions(item);
                    item.cancelRegion = None;
                    item.damageRegion = None;
                }
            }
            item.position += item.motion;
            self.ExecuteScript(&mut item.vms[0]);
            item.timer.Tick();
        }
    }

    // Remilia: the options circle around while she flies through bullets.
    fn UpdateRedNightlessCastleBomb(&mut self, bomb: &mut PlayerBombState) {
        let scarlet = bomb.callback == ScarletDevilDeathbomb;
        if bomb.timer.JustReached(0) {
            if scarlet {
                self.BeginBombSpell(bomb, 280, 320);
            } else {
                self.BeginBombSpell(bomb, 240, 290);
            }
            for n in 0..4 {
                bomb.workItems[n].position = self.player.optionStates[n].target;
            }
            bomb.secondaryWorkCursor = 0;
            self.SetSpeedMultipliers(0.0);
        }
        let time = bomb.timer.current;
        let center = self.player.position;
        // Left, top, bottom and right of the player.
        let offsets = [(-32.0, 0.0), (0.0, -32.0), (0.0, 32.0), (32.0, 0.0)];
        if time < 60 {
            let interp = time as f32 / 60.0;
            for (n, &(dx, dy)) in offsets.iter().enumerate() {
                let goal = Float3::new(center.x + dx, center.y + dy, center.z);
                let start = bomb.workItems[n].position;
                self.player.optionStates[n].target = (goal - start) * (interp * interp) + start;
            }
            return;
        }
        if bomb.timer.JustReached(60) {
            self.SetSpeedMultipliers(if scarlet { 3.0 } else { 2.0 });
            for option in &mut self.player.optionStates {
                option.vm.pendingInterrupt = 2;
            }
        }
        for (n, &(dx, dy)) in offsets.iter().enumerate() {
            self.player.optionStates[n].target = Float3::new(center.x + dx, center.y + dy, center.z);
        }
        self.player.CreateCircleCancelRegion(center, 96.0, 0.0, 0, 6);
        if self.player.shotTimer.current >= 5 {
            self.player.CreateRectCancelRegion(center, 96.0, 800.0, 6, 0);
            self.player.CreateRectCancelRegion(center, 800.0, 96.0, 6, 0);
        }
        if bomb.timer.JustReached(if scarlet { 279 } else { 239 }) {
            for option in &mut self.player.optionStates {
                option.lifecycleState = 1;
                option.timer.SetCurrent(0);
            }
        }
    }

    // Youmu: dash to the top and cut ever wider columns.
    fn UpdateSlashBomb(&mut self, bomb: &mut PlayerBombState) {
        let future = bomb.callback == SlashOfFutureEternityDeathbomb;
        if bomb.timer.JustReached(0) {
            if future {
                self.BeginBombSpell(bomb, 250, 300);
            } else {
                self.BeginBombSpell(bomb, 220, 270);
            }
            self.SetSpeedMultipliers(0.0);
            SetAndExecuteScriptIdx(
                &mut self.anmManager,
                &mut self.anmFiles,
                ANM_FILE_SLOT_PLAYER,
                &mut self.player.mainVm,
                0,
            );
            let item = &mut bomb.workItems[0];
            item.position = self.player.position;
            item.motion = item.position;
            item.motion.y = 416.0;
        }
        let time = bomb.timer.current;
        let start = bomb.workItems[0].position;
        if time < 40 {
            let interp = EaseOut(time as f32 / 40.0);
            self.player.position = (bomb.workItems[0].motion - start) * interp + start;
            return;
        }

        if bomb.timer.JustReached(70) {
            self.player.position.y = 32.0;
            let mut position = self.player.position;
            position.y = 224.0;
            self.player.CreateRectCancelRegion(position, 96.0, 448.0, 6, 60);
            let (first, firstLifetime, lasting) = if future { (500, 0, 100) } else { (300, 10, 80) };
            self.RectDamage(position, 96.0, 448.0, first, firstLifetime, 1);
            self.RectDamage(position, 96.0, 448.0, lasting, 60, 5);
        }
        // (frame, distance from the center column, damage)
        let columns: [(i32, f32, i32); 6] = [(80, 32.0, 100), (90, 64.0, 100), (100, 96.0, 80), (110, 128.0, 60), (120, 160.0, 50), (130, 192.0, 40)];
        let count = if future { 6 } else { 3 };
        for &(frame, distance, damage) in columns.iter().take(count) {
            if !bomb.timer.JustReached(frame) {
                continue;
            }
            for (side, interval) in [(-1.0, 2), (1.0, 3)] {
                let position = Float3::new(self.player.position.x + side * distance, 224.0, 0.0);
                self.player.CreateRectCancelRegion(position, 96.0, 448.0, 6, 60);
                self.RectDamage(position, 96.0, 448.0, damage, 40, interval);
            }
        }
        if bomb.timer.JustReached(if future { 130 } else { 100 }) {
            bomb.workItems[0].motion = self.player.position;
        }
        let back = if future { 150 } else { 120 };
        if time >= back && time < back + 30 {
            let interp = EaseOut((time - back) as f32 / 30.0);
            let top = bomb.workItems[0].motion;
            self.player.position = (start - top) * interp + top;
        } else if bomb.timer.JustReached(back + 30) {
            self.SetSpeedMultipliers(1.0);
        }
    }

    fn SpawnGhostRings(&mut self, bomb: &mut PlayerBombState) {
        // (script, turn per frame, growth per frame) of the four rings
        let rings = [(18, 0.01308997, 2.0), (19, -0.01308997, 2.0), (18, 0.01570796, 1.5), (19, -0.01570796, 1.5)];
        let position = self.player.position;
        for (ring, &(script, turn, growth)) in rings.iter().enumerate() {
            for i in 0..16 {
                let item = &mut bomb.workItems[ring * 16 + i];
                item.state = ACTIVE;
                self.SetBombScript(&mut item.vms[0], script);
                item.angle = i as f32 * ZUN_PI / 8.0 - ZUN_PI;
                item.motionStep = turn;
                item.pathPoints[0] = position;
                item.position = position;
                item.damageRegion = Some(self.CircleDamage(position, 24.0, 0.0, 50, 500, 1, 800));
                item.cancelRegion = Some(self.player.CreateCircleCancelRegion(position, 24.0, 0.0, 500, 6));
                item.motion = Float3::new(0.0, growth, 0.0);
            }
        }
    }

    // Yuyuko: spiralling butterflies.
    fn UpdateGhastlyDreamBomb(&mut self, bomb: &mut PlayerBombState) {
        let eternal = bomb.callback == EternalSleepInDreamlandDeathbomb;
        if bomb.timer.JustReached(0) {
            self.BeginBombSpell(bomb, 300, 350);
            self.SpawnGhostRings(bomb);
            self.SetSpeedMultipliers(0.8);
        }
        let time = bomb.timer.current;
        if eternal && (60..200).contains(&time) && bomb.timer.IsPeriodic(20) {
            let scatter = self.anmManager.rng.GetRandomF32SignedInRange(ZUN_PI);
            let position = self.player.position;
            let mut spawned = 0;
            for (i, item) in bomb.workItems.iter_mut().enumerate() {
                if item.state != INACTIVE {
                    continue;
                }
                item.state = ACTIVE;
                self.SetBombScript(&mut item.vms[0], 20);
                item.angle = AddNormalizeAngle(i as f32 * ZUN_PI / 8.0, scatter);
                item.motionStep = 0.0;
                item.pathPoints[0] = position;
                item.position = position;
                item.damageRegion = Some(self.CircleDamage(position, 64.0, 0.0, 100, 500, 1, 1200));
                item.cancelRegion = Some(self.player.CreateCircleCancelRegion(position, 64.0, 0.0, 500, 6));
                item.motion = Float3::new(0.0, 8.0, 0.0);
                spawned += 1;
                if spawned >= 16 {
                    break;
                }
            }
        }

        for item in &mut bomb.workItems {
            if item.state == INACTIVE {
                continue;
            }
            let previous = item.position;
            item.motion.x += item.motion.y;
            item.angle = AddNormalizeAngle(item.angle, item.motionStep);
            item.position = Polar(item.angle, item.motion.x) + item.pathPoints[0];
            item.pathPoints[1] = item.position - previous;
            let mut finished = item.motion.x >= 500.0;
            if !finished {
                self.MoveRegions(item);
                finished = self.ExecuteScript(&mut item.vms[0]);
            }
            if finished {
                item.state = INACTIVE;
                self.DeactivateRegions(item);
            }
        }
    }

    /// Stands in for SetBombBackgroundTint; drawn under everything else.
    pub fn DrawBombBackground(&self, list: &mut DrawList) {
        let bomb = &self.player.bombState;
        if !bomb.isInUse {
            return;
        }
        let rgb = match bomb.callback {
            FantasySealBlinkDeathbomb | EternalNightQuadrupleBarrierDeathbomb | ReturnInanimatenessDeathbomb => 0x2020d0,
            NightMistPhantomKillerDeathbomb => 0x202080,
            RedNightlessCastleBomb => 0xd02020,
            ScarletDevilDeathbomb => 0xf00000,
            EternalSleepInDreamlandDeathbomb => 0x802020,
            _ => 0x404040,
        };
        let time = bomb.timer.current;
        let ramp = time.min(bomb.duration - time).clamp(0, 60) as f32 / 60.0;
        FillPlayfield(list, rgb, 0.35 * ramp);
    }

    pub fn DrawBomb(&self, list: &mut DrawList) {
        let bomb = &self.player.bombState;
        for effect in &bomb.barriers {
            let limit = if effect.rotating { 50 } else { 40 };
            if effect.timer.current > limit + 40 || effect.radius <= 0.0 {
                continue;
            }
            let mut angle = effect.angle + ZUN_PI / 4.0;
            let radius = effect.radius * 0.7071067;
            for _ in 0..4 {
                let position = Polar(angle, radius) + effect.center;
                angle += ZUN_PI / 2.0;
                let color = [0.8, 0.5, 1.0, 0.5];
                FillRect(list, position, radius * 2.0, effect.shapeThickness.min(12.0), angle, color);
            }
        }
        if !bomb.isInUse || bomb.workItems.len() < 128 {
            return;
        }
        let time = bomb.timer.current;
        match bomb.callback {
            MasterSparkBomb | FinalSparkDeathbomb => {
                for (i, source) in bomb.workItems[0].vms.iter().enumerate() {
                    let mut vm = *source;
                    let mut angle = (i as f32 - 2.0) * ZUN_PI / 15.0 - ZUN_PI / 2.0;
                    if angle < -ZUN_PI {
                        angle += ZUN_2PI;
                    }
                    let reach = vm.spriteSize.x * vm.scale.x / 2.0;
                    vm.pos = self.player.position;
                    vm.pos.x += angle.cos() * reach;
                    vm.pos.y += angle.sin() * reach;
                    vm.rotation.z = angle;
                    self.DrawVm(list, vm);
                }
            }
            EternalNightQuadrupleBarrierDeathbomb => {
                for source in bomb.workItems[0].vms.iter().take(2) {
                    let mut vm = *source;
                    vm.pos = bomb.workItems[0].position + vm.pos2;
                    self.DrawVm(list, vm);
                }
            }
            QuadrupleBarrierBomb
            | ArtfulSacrificeBomb
            | ReturnInanimatenessDeathbomb
            | RedNightlessCastleBomb
            | ScarletDevilDeathbomb
            | SlashOfPresentWorldBomb
            | SlashOfFutureEternityDeathbomb => {}
            kind => {
                let count = match kind {
                    FantasyOrbBomb => 16,
                    KillingDollBomb | NightMistPhantomKillerDeathbomb | GhastlyDreamBomb => 96,
                    _ => 128,
                };
                for item in bomb.workItems.iter().take(count) {
                    if item.state == INACTIVE {
                        continue;
                    }
                    let mut vm = item.vms[0];
                    match kind {
                        FantasyOrbBomb | FantasySealBlinkDeathbomb => vm.pos = item.position + vm.pos2,
                        KillingDollBomb | NightMistPhantomKillerDeathbomb => {
                            vm.rotation.z = item.angle;
                            vm.pos = item.position;
                        }
                        _ => {
                            vm.rotation.z = VectorAngle(item.pathPoints[1].y, item.pathPoints[1].x);
                            vm.pos = item.position;
                        }
                    }
                    self.DrawVm(list, vm);
                }
            }
        }

        // Full screen flashes.
        match bomb.callback {
            SlashOfPresentWorldBomb | SlashOfFutureEternityDeathbomb if (70..160).contains(&time) => {
                let rgb = if bomb.callback == SlashOfFutureEternityDeathbomb { 0xff0000 } else { 0xffffff };
                let alpha = if time < 100 { 1.0 } else { 1.0 - (time - 100) as f32 / 60.0 };
                FillPlayfield(list, rgb, alpha * 0.8);
            }
            ReturnInanimatenessDeathbomb if (90..=220).contains(&time) => {
                let alpha = if time <= 120 { (time - 90) as f32 / 30.0 } else { 0.44 };
                FillPlayfield(list, 0xffffff, alpha);
            }
            _ => {}
        }
    }
}
