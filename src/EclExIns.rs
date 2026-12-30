//! The 32 special instructions of the boss scripts (EclExIns.cpp).
//! Purely visual ones (screen pulses, shakes, tints, barrier drawing, night
//! blindness, spell card cut-ins) do nothing here.

use crate::th08::{Globals, ANM_FILE_SLOT_BULLET_AND_EFFECT};
use crate::BulletManager::{BULLET_STATE_UNUSED, BULLET_TRANSFORM_ECL_EX_TRIGGER_MARKER, MAX_BULLETS};
use crate::EnemyManager::Enemy;
use crate::Float3::Float3;
use crate::Global::AddNormalizeAngle;
use crate::ItemManager::{ITEM_BOMB, ITEM_EXTEND, ITEM_STATE_DEFAULT};
use crate::ZunColor::COLOR_A;
use crate::ZunMath::{VectorAngle, ZUN_2PI, ZUN_PI};

/// Zones of one barrier: inner square, ring, and the outside.
struct Barrier {
    inner: [f32; 4],
    outer: [f32; 4],
    previousOuter: [f32; 4],
    centerY: f32,
    big: f32,
    small: f32,
}

const NARROW_BARRIER: Barrier = Barrier {
    inner: [124.11774, 259.88226, 140.11774, 275.88226],
    outer: [56.23549, 327.76453, 72.23549, 343.76453],
    previousOuter: [56.23549, 327.76453, 72.23549, 343.76453],
    centerY: 208.0,
    big: 135.76451,
    small: 67.882256,
};
const MEDIUM_BARRIER: Barrier = Barrier {
    inner: [112.80403, 271.19595, 128.80403, 287.19595],
    outer: [33.60807, 350.39194, 49.60807, 366.39194],
    previousOuter: [33.60807, 350.39194, 49.60807, 366.39194],
    centerY: 208.0,
    big: 158.39194,
    small: 79.19597,
};
const WIDE_BARRIER: Barrier = Barrier {
    inner: [56.23549, 327.76453, 88.23549, 359.76453],
    outer: [-32.0, 416.0, 0.0, 448.0],
    previousOuter: [-31.1, 416.0, 0.0, 448.0],
    centerY: 224.0,
    big: 224.0,
    small: 135.76451,
};

fn Inside(position: &Float3, rect: &[f32; 4]) -> bool {
    position.x > rect[0] && position.x < rect[1] && position.y > rect[2] && position.y < rect[3]
}

impl Globals {
    /// g_EclExInsn[index]. `offset` is the instruction that named it.
    pub fn CallExInstruction(&mut self, index: i32, enemy: &mut Enemy, offset: usize) {
        // Operand 1, the `value` field of EclExInstruction.
        let value = self.eclManager.ReadInt(offset + 16);
        match index {
            // ConfigureNightBlindness, TriggerShortScreenPulse: visual
            0 | 1 => {}
            2 => self.UpdateBouncingEnemyMotion(enemy),
            // Start*BulletWarpBarrier and StopBulletWarpBarrier only draw.
            3 | 5 | 6 | 20 => {}
            4 => self.WarpBulletsAcrossBarrier(&NARROW_BARRIER),
            7 => self.WarpBulletsAcrossBarrier(&WIDE_BARRIER),
            21 => self.WarpBulletsAcrossBarrier(&MEDIUM_BARRIER),
            8 => self.SynchronizeOrbitingChildFormation(enemy),
            // Narrow, medium and wide rotating lasers
            9 => {
                let position = enemy.worldPosition;
                self.UpdateRotatingLaserHitbox(enemy, position, 160.0, 128.0);
            }
            11 => {
                let position = enemy.position;
                self.UpdateRotatingLaserHitbox(enemy, position, 240.0, 192.0);
            }
            25 => {
                let position = enemy.worldPosition;
                self.UpdateRotatingLaserHitbox(enemy, position, 288.0, 224.0);
            }
            12 => self.ReisenFreezeBullets(enemy),
            14 => self.AdvanceReisenBulletPhase(enemy),
            // Screen pulses, shakes and tint
            10 | 13 | 15 | 17 => {}
            16 => self.TriggerChildrenNearMarkedBullets(enemy),
            18 => self.SetFrameRateDivisor(value),
            // PublishCurrentSpellCardNumber
            19 => enemy.activeEclContext.intVariables[0] = self.spellcardNumber,
            // MokouResurrection, HideSpellCardPresentation: cut-ins
            22 | 23 => {}
            // PublishCapturedSpellCardCount: captures are not tracked yet.
            24 => enemy.activeEclContext.intVariables[0] = 0,
            // SetScriptedUpdateFreeze
            26 => self.gameManager.scriptedUpdateFreeze = value & 0xff != 0,
            27 => self.SpawnEnemiesFromMarkedBullets(enemy),
            28 => self.EnterScaledBulletTime(value),
            29 => self.ExitScaledBulletTime(),
            // SetScreenEffectCounter
            30 => {}
            // SpawnBombOrExtendItem
            31 => {
                let kind = if self.player.bombState.isInUse { ITEM_BOMB } else { ITEM_EXTEND };
                self.SpawnItem(enemy.position, kind, ITEM_STATE_DEFAULT);
            }
            _ => {
                self.unported.insert((136, index));
            }
        }
    }

    fn UpdateBouncingEnemyMotion(&mut self, enemy: &mut Enemy) {
        let mut changed = false;
        if enemy.position.x <= 0.0 || enemy.position.x >= 384.0 {
            enemy.velocity.x = -enemy.velocity.x;
            changed = true;
        }
        if enemy.velocity.y < enemy.activeEclContext.floatVariables[7] {
            enemy.velocity.y += enemy.activeEclContext.floatVariables[6];
            changed = true;
        }
        if enemy.position.y < -64.0 {
            enemy.velocity.y = -enemy.velocity.y;
            changed = true;
        } else if enemy.position.y >= 480.0 {
            enemy.allowOffscreen = false;
        }
        if changed {
            enemy.movementAngle = VectorAngle(enemy.velocity.y, enemy.velocity.x);
        }
    }

    /// Bullets crossing a zone border reappear mirrored through the barrier.
    fn WarpBulletsAcrossBarrier(&mut self, barrier: &Barrier) {
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED {
                continue;
            }
            if bullet.zoneTransitionCooldownFrames != 0 {
                bullet.zoneTransitionCooldownFrames -= 1;
                continue;
            }
            let previousPosition = bullet.position - bullet.velocity;
            let zone = |position: &Float3, outer: &[f32; 4]| {
                if Inside(position, &barrier.inner) {
                    0
                } else if Inside(position, outer) {
                    1
                } else {
                    2
                }
            };
            let currentZone = zone(&bullet.position, &barrier.outer);
            let previousZone = zone(&previousPosition, &barrier.previousOuter);
            if currentZone == previousZone {
                continue;
            }
            bullet.zoneTransitionCooldownFrames = 2;
            bullet.velocity = bullet.velocity * -1.0;
            let ratio = if currentZone == 0 || previousZone == 0 {
                barrier.big / barrier.small
            } else {
                barrier.small / barrier.big
            };
            bullet.position.x = (bullet.position.x - 192.0) * ratio + 192.0;
            bullet.position.y = (bullet.position.y - barrier.centerY) * ratio + barrier.centerY;
            bullet.angle = AddNormalizeAngle(bullet.angle, ZUN_PI);
        }
    }

    /// Spreads the familiars of one group evenly around their orbit.
    fn SynchronizeOrbitingChildFormation(&mut self, enemy: &mut Enemy) {
        let groupId = enemy.activeEclContext.extraIntVariables[2];
        let Some(parent) = enemy.parentEnemy else {
            return;
        };
        // The attachment chain in order. None stands for `enemy` itself.
        let mut chain: Vec<(u32, Option<usize>)> = self
            .enemyManager
            .ChildrenOf(parent)
            .into_iter()
            .map(|(sequence, slot)| (sequence, Some(slot)))
            .collect();
        chain.push((enemy.attachSequence, None));
        chain.sort_by_key(|&(sequence, _)| sequence);

        let mut count = 0;
        let mut first = None;
        for &(_, member) in &chain {
            let context = match member {
                None => &mut enemy.activeEclContext,
                Some(slot) => match self.enemyManager.enemies[slot].as_mut() {
                    Some(other) => &mut other.activeEclContext,
                    None => continue,
                },
            };
            if context.extraIntVariables[2] == groupId {
                context.extraIntVariables[1] = count;
                if count == 0 {
                    first = Some(member);
                }
                count += 1;
            }
        }

        let context = &mut enemy.activeEclContext;
        context.intVariables[5] = 0;
        if context.intVariables[6] != count {
            if context.intVariables[6] != 0 {
                context.intVariables[5] = 1;
            }
            context.intVariables[6] = count;
        }
        let index = context.extraIntVariables[1];
        context.intVariables[7] += 1;
        if index == 0 || count == 0 {
            return;
        }

        let leader = match first {
            Some(Some(slot)) => self.enemyManager.enemies[slot].as_ref(),
            _ => None,
        };
        let Some(leader) = leader else {
            return;
        };
        let mut targetAngle = AddNormalizeAngle(leader.orbitAngle, index as f32 * ZUN_2PI / count as f32);
        if leader.activeEclContext.intVariables[7] != enemy.activeEclContext.intVariables[7] {
            targetAngle = AddNormalizeAngle(targetAngle, leader.orbitAngularVelocity);
        }
        let mut delta = targetAngle - AddNormalizeAngle(enemy.orbitAngle, enemy.orbitAngularVelocity);
        if delta.abs() > ZUN_PI {
            delta += if delta > 0.0 { -ZUN_2PI } else { ZUN_2PI };
        }
        enemy.orbitAngle = AddNormalizeAngle(enemy.orbitAngle, delta * 0.02);
    }

    fn UpdateRotatingLaserHitbox(&mut self, enemy: &mut Enemy, from: Float3, outerWidth: f32, innerWidth: f32) {
        let origin = Float3::new(
            from.x - enemy.activeEclContext.floatVariables[0],
            from.y - enemy.activeEclContext.floatVariables[1],
            0.0,
        );
        let outerSize = Float3::new(590.0, outerWidth, 0.0);
        let innerSize = Float3::new(590.0, innerWidth, 0.0);
        let center = Float3::new(outerSize.x / 2.0 + origin.x, origin.y, 0.0);
        let angle = enemy.vm.rotation.z;
        if enemy.bossTimer.IsPeriodic(12) {
            self.CalcLaserHitbox(center, innerSize, origin, angle, true);
        }
        self.CalcLaserHitbox(center, outerSize, origin, angle, false);
    }

    /// Toggles marked bullets between their normal and frozen (harmless) form.
    fn ReisenFreezeBullets(&mut self, enemy: &mut Enemy) {
        let mask = enemy.activeEclContext.intVariables[0] as u32;
        let angle = enemy.activeEclContext.floatVariables[0];
        let speed = enemy.activeEclContext.floatVariables[1];
        let anm = &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED || bullet.transformFlags & mask == 0 {
                continue;
            }
            let vm = &mut bullet.sprites.bulletVm;
            let sprite = vm.activeSpriteIndex;
            if vm.r#type == 1 {
                vm.r#type = 0;
                vm.blendMode = 1;
                anm.SetSprite(vm, sprite + 16);
                bullet.collisionDisabled = true;
                bullet.velocity.FromAngleMagnitude(angle, speed);
            } else {
                vm.r#type = 1;
                vm.blendMode = 0;
                anm.SetSprite(vm, sprite - 16);
                bullet.collisionDisabled = false;
                bullet.velocity.FromAngleMagnitude(bullet.angle, bullet.speed);
            }
        }

        let pause = enemy.activeEclContext.intVariables[1] == 0;
        let parent = enemy.enemyIndex;
        for child in self.enemyManager.enemies.iter_mut().flatten() {
            if child.parentEnemy == Some(parent) {
                child.forcePause = pause;
            }
        }
    }

    fn AdvanceReisenBulletPhase(&mut self, enemy: &mut Enemy) {
        let mask = enemy.activeEclContext.intVariables[0] as u32;
        let speed = enemy.activeEclContext.floatVariables[1];
        let anm = &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED || bullet.transformFlags & mask == 0 {
                continue;
            }
            let vm = &mut bullet.sprites.bulletVm;
            let sprite = vm.activeSpriteIndex;
            if vm.r#type == 1 {
                vm.r#type = 0;
                vm.blendMode = 1;
                vm.color1.Set(COLOR_A, 0);
                anm.SetSprite(vm, sprite + 16);
                bullet.collisionDisabled = true;
                bullet.velocity.FromAngleMagnitude(bullet.angle, speed);
            } else if vm.r#type == 0 {
                vm.r#type = 2;
                vm.color1.Set(COLOR_A, 0);
                vm.StartColor1AlphaInterpolation(15, 0, 0, 255);
            } else {
                vm.r#type = 1;
                vm.blendMode = 0;
                anm.SetSprite(vm, sprite - 16);
                bullet.collisionDisabled = false;
                bullet.velocity.FromAngleMagnitude(bullet.angle, bullet.speed);
            }
        }
    }

    fn TriggerChildrenNearMarkedBullets(&mut self, enemy: &mut Enemy) {
        let parent = enemy.enemyIndex;
        let timer = enemy.activeEclContext.intVariables[7];
        for bullet in &self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED
                || bullet.transformFlags & BULLET_TRANSFORM_ECL_EX_TRIGGER_MARKER == 0
            {
                continue;
            }
            for child in self.enemyManager.enemies.iter_mut().flatten() {
                if child.parentEnemy != Some(parent) || child.activeEclContext.extraIntVariables[2] != 0 {
                    continue;
                }
                let delta = bullet.position - child.position;
                if delta.x * delta.x + delta.y * delta.y + delta.z * delta.z < 4096.0 {
                    child.activeEclContext.extraIntVariables[2] = 60;
                    child.activeEclContext.intVariables[7] = timer;
                }
            }
        }
    }

    /// The web build slows the whole game by skipping logic frames, which
    /// stands for framerateMultiplier = 1 / value.
    fn SetFrameRateDivisor(&mut self, value: i32) {
        self.framerateDivisor = value.clamp(1, 16) as u32;
    }

    fn SpawnEnemiesFromMarkedBullets(&mut self, enemy: &mut Enemy) {
        for slot in 0..MAX_BULLETS.min(self.bulletManager.bullets.len()) {
            let bullet = &mut self.bulletManager.bullets[slot];
            if bullet.state == BULLET_STATE_UNUSED
                || bullet.transformFlags & BULLET_TRANSFORM_ECL_EX_TRIGGER_MARKER == 0
            {
                continue;
            }
            bullet.transformFlags &= !BULLET_TRANSFORM_ECL_EX_TRIGGER_MARKER;
            let position = bullet.position;
            enemy.activeEclContext.floatVariables[0] = bullet.angle;
            let context = enemy.activeEclContext;
            self.SpawnEnemy2(context.extraIntVariables[2], position, 800, -2, 10, &context);
        }
    }

    fn EnterScaledBulletTime(&mut self, value: i32) {
        self.SetFrameRateDivisor(value);
        let anm = &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state == BULLET_STATE_UNUSED {
                continue;
            }
            bullet.baseSpriteIndex = bullet.sprites.bulletVm.activeSpriteIndex;
            if (96..=111).contains(&bullet.sprites.bulletVm.activeSpriteIndex) {
                anm.SetSprite(&mut bullet.sprites.bulletVm, 111);
            }
        }
    }

    fn ExitScaledBulletTime(&mut self) {
        let anm = &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
        for bullet in &mut self.bulletManager.bullets {
            if bullet.state != BULLET_STATE_UNUSED
                && (96..=111).contains(&bullet.sprites.bulletVm.activeSpriteIndex)
            {
                anm.SetSprite(&mut bullet.sprites.bulletVm, bullet.baseSpriteIndex);
            }
        }
        self.framerateDivisor = 1;
    }
}
