//! Helpers of the ECL opcodes (EclDependencies.cpp and EclHelpers.cpp).

use crate::th08::{Globals, ANM_FILE_SLOT_ENEMY_COMMON, ANM_FILE_SLOT_ENEMY_STAGE};
use crate::EclManager::{EclRawInstruction, MAX_ECL_CALL_DEPTH};
use crate::EnemyManager::{
    Ease, Enemy, ENEMY_ANM_DIRECTION_IDLE, ENEMY_ANM_DIRECTION_LEFT, ENEMY_ANM_DIRECTION_RIGHT,
    ENEMY_ANM_DIRECTION_UNINITIALIZED, ENEMY_MOVEMENT_MODE_INTERPOLATED, ENEMY_MOVEMENT_MODE_POLAR,
};
use crate::Float3::Float3;
use crate::Global::AddNormalizeAngle;
use crate::ZunMath::VectorAngle;

const BULLET_TRANSFORM_ONLY_WHEN_PLAYER_YOUKAI: u32 = 0x8000;
const BULLET_TRANSFORM_ONLY_WHEN_PLAYER_HUMAN: u32 = 0x10000;

pub fn AnmBank(enemy: &Enemy) -> usize {
    if enemy.alternateAnmBank {
        ANM_FILE_SLOT_ENEMY_STAGE
    } else {
        ANM_FILE_SLOT_ENEMY_COMMON
    }
}

impl Globals {
    pub fn ConfigurePolarMotion(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let angle = self.ReadFloat(enemy, ins, 2);
        let angle = AddNormalizeAngle(angle, 0.0);
        let speed = self.ReadFloat(enemy, ins, 3);
        self.StartDisplacement(enemy, ins, angle, speed);
        if enemy.mirrorMovementX {
            enemy.movementInterpolationDelta.x = -enemy.movementInterpolationDelta.x;
        }
    }

    pub fn StartTimedPolarDisplacement(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction, angle: f32) {
        let speed = self.ReadFloat(enemy, ins, 2);
        self.StartDisplacement(enemy, ins, angle, speed);
    }

    fn StartDisplacement(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction, angle: f32, speed: f32) {
        let duration = self.ReadInt(enemy, ins, 0);
        let easing = self.ReadInt(enemy, ins, 1);
        enemy.movementInterpolationDelta =
            Float3::new(angle.cos() * speed * duration as f32, angle.sin() * speed * duration as f32, 0.0);
        enemy.movementInterpolationOrigin = enemy.worldPosition;
        enemy.movementDuration = duration;
        enemy.movementTimer.SetCurrent(duration);
        enemy.movementEasing = (easing & 7) as u8;
        enemy.movementMode = ENEMY_MOVEMENT_MODE_INTERPOLATED;
    }

    pub fn ConfigureRelativeMotion(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let x = self.ReadFloat(enemy, ins, 2);
        let y = self.ReadFloat(enemy, ins, 3);
        enemy.movementInterpolationDelta = Float3::new(x, y, 0.0) - enemy.worldPosition;
        enemy.movementInterpolationOrigin = enemy.position;
        let duration = self.ReadInt(enemy, ins, 0);
        let easing = self.ReadInt(enemy, ins, 1);
        enemy.movementDuration = duration;
        enemy.movementTimer.SetCurrent(duration);
        enemy.movementEasing = (easing & 7) as u8;
        enemy.movementMode = ENEMY_MOVEMENT_MODE_INTERPOLATED;
        enemy.velocity = Float3::default();
        if enemy.mirrorMovementX {
            enemy.movementInterpolationDelta.x = -enemy.movementInterpolationDelta.x;
        }
    }

    pub fn BeginBoundaryAwareMove(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let rng = &mut self.anmManager.rng;
        let mut angle = if self.player.position.x < enemy.position.x {
            AddNormalizeAngle(rng.GetRandomF32InRange(1.5707964) + 2.3561945, 0.0)
        } else {
            rng.GetRandomF32InRange(1.5707964) - 0.78539819
        };
        let bounds = enemy.movementBounds;
        if enemy.position.x < bounds.lower.x + 96.0 {
            if angle > 1.5707964 {
                angle = 3.1415927 - angle;
            } else if angle < -1.5707964 {
                angle = -3.1415927 - angle;
            }
        }
        if enemy.position.x > bounds.upper.x - 96.0 {
            if angle < 1.5707964 && angle >= 0.0 {
                // ZUN subtracts the current movement angle here, not `angle`.
                angle = 3.1415927 - enemy.movementAngle;
            } else if angle > -1.5707964 && angle <= 0.0 {
                angle = -3.1415927 - angle;
            }
        }
        self.FinishRandomMove(enemy, ins, angle);
    }

    pub fn ApplyRandomBiasedMove(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let player = self.player.position.x;
        let own = enemy.position.x;
        let rng = &mut self.anmManager.rng;
        let angle = if rng.GetRandomU32InRange(4) != 0 {
            let left = if player < own {
                own - player < (player + 384.0) - own
            } else {
                !(player - own < own - (player - 384.0))
            };
            if left {
                AddNormalizeAngle(rng.GetRandomF32InRange(1.5707964) + 2.3561945, 0.0)
            } else {
                AddNormalizeAngle(rng.GetRandomF32InRange(1.5707964) - 0.78539819, 0.0)
            }
        } else {
            rng.GetRandomF32SignedInRange(3.1415927)
        };
        self.FinishRandomMove(enemy, ins, angle);
    }

    fn FinishRandomMove(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction, mut angle: f32) {
        let bounds = enemy.movementBounds;
        if enemy.position.y < bounds.lower.y + 48.0 && angle < 0.0 {
            angle = -angle;
        }
        if enemy.position.y > bounds.upper.y - 48.0 && angle > 0.0 {
            angle = -angle;
        }
        if self.ReadInt(enemy, ins, 0) <= 0 {
            enemy.movementAngle = angle;
            enemy.speed = self.ReadFloat(enemy, ins, 2);
            enemy.movementMode = ENEMY_MOVEMENT_MODE_POLAR;
            enemy.movementDuration = 0;
            enemy.movementTimer.SetCurrent(0);
        } else {
            self.StartTimedPolarDisplacement(enemy, ins, angle);
        }
    }

    pub fn ApplyInterpolationOperation(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let end = self.ReadFloat(enemy, ins, 1);
        let start = self.ReadFloat(enemy, ins, 2);
        let weight = self.ReadFloat(enemy, ins, 3);
        self.WriteFloat(enemy, ins, 0, (end - start) * weight + start);
    }

    pub fn InstallInterpolationSlot(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let variable = self.eclManager.ReadFloat(ins.Operand(0));
        let free = enemy
            .activeEclContext
            .interpolationSlots
            .iter()
            .position(|slot| !slot.active || slot.affectedVariable == variable);
        let Some(index) = free else {
            return;
        };
        let duration = self.ReadInt(enemy, ins, 1);
        let callbackIndex = self.ReadInt(enemy, ins, 2);
        let easing = self.ReadInt(enemy, ins, 3);
        let mut parameters = [0.0; 4];
        for (n, parameter) in parameters.iter_mut().enumerate() {
            *parameter = self.ReadFloat(enemy, ins, 4 + n);
        }
        let slot = &mut enemy.activeEclContext.interpolationSlots[index];
        slot.active = true;
        slot.timer.SetCurrent(0);
        slot.affectedVariable = variable;
        slot.duration = duration;
        slot.callbackIndex = callbackIndex;
        slot.easing = easing;
        slot.parameters = parameters;
    }

    /// The per-frame interpolation loop at the end of RunEcl.
    pub fn RunInterpolationSlots(&mut self, enemy: &mut Enemy) {
        let saved = enemy.position;
        let mut restorePosition = false;
        for index in 0..8 {
            let mut slot = enemy.activeEclContext.interpolationSlots[index];
            if !slot.active {
                continue;
            }
            slot.timer.Tick();
            if slot.timer.current >= slot.duration {
                slot.timer.SetCurrent(slot.duration);
            }
            let progress = if slot.duration > 0 {
                slot.timer.current as f32 / slot.duration as f32
            } else {
                1.0
            };
            let t = Ease(slot.easing, progress);
            let mut p = [0.0; 4];
            for n in 0..4 {
                p[n] = self.ResolveFloat(enemy, slot.parameters[n]);
            }
            let value = if slot.callbackIndex == 7 {
                // Hermite
                (t - 1.0) * (t - 1.0) * (2.0 * t + 1.0) * p[0]
                    + t * t * (3.0 - 2.0 * t) * p[1]
                    + (1.0 - t) * (1.0 - t) * t * p[2]
                    + (t - 1.0) * t * t * p[3]
            } else {
                (p[1] - p[0]) * t + p[0]
            };
            if let Some(variable) = self.FloatVariableMut(enemy, slot.affectedVariable as i32) {
                *variable = value;
            } else {
                slot.affectedVariable = value;
            }
            if slot.timer.current >= slot.duration {
                slot.active = false;
            }
            if (10042..=10044).contains(&(slot.affectedVariable as i32)) {
                restorePosition = true;
            }
            enemy.activeEclContext.interpolationSlots[index] = slot;
        }

        if restorePosition {
            enemy.velocity.x = enemy.position.x - saved.x;
            enemy.velocity.y = enemy.position.y - saved.y;
            enemy.movementAngle = VectorAngle(enemy.velocity.y, enemy.velocity.x);
            enemy.position = saved;
        }
    }

    pub fn CallSubOnEnemy(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction, subId: i32) {
        enemy.activeEclContext.currentInstr = ins.Next();
        let depth = enemy.activeEclCallStackDepth.clamp(0, MAX_ECL_CALL_DEPTH as i16 - 1);
        if !enemy.disableEclCallStack {
            enemy.activeEclCallStack[depth as usize] = enemy.activeEclContext;
        }
        self.eclManager.CallEclSub(&mut enemy.activeEclContext, subId as i16);
        enemy.activeEclContext.callParameterInts = self.callParameters.ints;
        enemy.activeEclContext.callParameterFloats = self.callParameters.floats;
        if !enemy.disableEclCallStack && depth < MAX_ECL_CALL_DEPTH as i16 - 1 {
            enemy.activeEclCallStackDepth = depth + 1;
        }
    }

    pub fn SetPrimaryAnmScripts(&mut self, enemy: &mut Enemy, scripts: [i32; 6]) {
        enemy.anmScripts.idleInitial = scripts[0] as i16;
        enemy.anmScripts.moveLeft = scripts[1] as i16;
        enemy.anmScripts.moveRight = scripts[2] as i16;
        enemy.anmScripts.idleFromLeft = scripts[3] as i16;
        enemy.anmScripts.idleFromRight = scripts[4] as i16;
        enemy.anmScripts.special = scripts[5] as i16;
        enemy.anmDirection = ENEMY_ANM_DIRECTION_UNINITIALIZED;
    }

    pub fn SetExtraAnmScript(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        let index = self.ReadInt(enemy, ins, 0);
        let script = self.ReadInt(enemy, ins, 1);
        let bank = AnmBank(enemy);
        let Some(vm) = usize::try_from(index).ok().and_then(|i| enemy.secondaryVms.get_mut(i)) else {
            return;
        };
        if script >= 0 {
            self.SetAnmScript(bank, vm, script);
        } else {
            vm.scriptIndex = -1;
        }
    }

    pub fn DispatchShotInstruction(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        // ShotArgs: i16 type, i16 color, then seven 4-byte fields. The flag
        // bits count the two i16 separately, so they are one ahead of the index.
        let types = self.eclManager.ReadInt(ins.Operand(0));
        let transformFlags = self.eclManager.ReadInt(ins.Operand(7)) as u32;
        if (transformFlags & BULLET_TRANSFORM_ONLY_WHEN_PLAYER_YOUKAI != 0 && !enemy.youkaiAligned)
            || (transformFlags & BULLET_TRANSFORM_ONLY_WHEN_PLAYER_HUMAN != 0 && enemy.youkaiAligned)
        {
            return;
        }
        let dx = enemy.worldPosition.x - self.player.position.x;
        let dy = enemy.worldPosition.y - self.player.position.y;
        if enemy.minimumPlayerDistanceSquared > 0.0 && dx * dx + dy * dy < enemy.minimumPlayerDistanceSquared {
            return;
        }

        let mut bulletType = i32::from(types as i16);
        let mut color = types >> 16;
        if ins.IsVar(0) {
            bulletType = self.ResolveInt(enemy, bulletType);
        }
        let mut counts = [0i32; 2];
        for (n, count) in counts.iter_mut().enumerate() {
            let raw = self.eclManager.ReadInt(ins.Operand(1 + n));
            *count = if ins.IsVar(2 + n) { self.ResolveInt(enemy, raw) } else { raw };
        }
        let mut values = [0f32; 4];
        for (n, value) in values.iter_mut().enumerate() {
            let raw = self.eclManager.ReadFloat(ins.Operand(3 + n));
            *value = if ins.IsVar(4 + n) { self.ResolveFloat(enemy, raw) } else { raw };
        }
        let [mut speed1, mut speed2, angle, angleStep] = values;
        let mut count1 = counts[0] as i16;
        let mut count2 = counts[1] as i16;

        if !self.spellcardActive {
            let rank = enemy.bulletRankInfluence;
            let game = &self.gameManager;
            count1 = count1.wrapping_add(
                game.ScaleIntBasedOnRank(i32::from(rank.count1Low), i32::from(rank.count1High)) as i16,
            );
            if count1 <= 0 {
                count1 = 1;
            }
            count2 = count2.wrapping_add(
                game.ScaleIntBasedOnRank(i32::from(rank.count2Low), i32::from(rank.count2High)) as i16,
            );
            if count2 <= 0 {
                count2 = 1;
            }
            if speed1 != 0.0 {
                speed1 += game.ScaleFloatBasedOnRank(rank.speedLow, rank.speedHigh);
                if speed1 < 0.3 {
                    speed1 = 0.3;
                }
            }
            speed2 += game.ScaleFloatBasedOnRank(rank.speedLow, rank.speedHigh) / 2.0;
            if speed2 < 0.3 {
                speed2 = 0.3;
            }
        }
        if ins.IsVar(1) {
            color = self.ResolveInt(enemy, color);
        }

        let descriptor = &mut enemy.bulletSpawnDescriptor;
        descriptor.position = enemy.worldPosition + enemy.shootOffset;
        descriptor.bulletType = bulletType as i16;
        descriptor.color = color as i16;
        // Opcodes 96..104 are the nine aim modes.
        descriptor.aimMode = (ins.opcode - 96) as u16;
        descriptor.count1 = count1;
        descriptor.count2 = count2;
        descriptor.angle = angle;
        descriptor.angleStep = angleStep;
        descriptor.speed1 = speed1;
        descriptor.speed2 = speed2;
        descriptor.transformFlags = transformFlags;
        self.SpawnBulletPattern(descriptor);
    }

    pub fn UpdateShotAndAnm(&mut self, enemy: &mut Enemy) {
        if enemy.life <= 0 {
            return;
        }
        if enemy.shootIntervalFrames > 0 {
            enemy.shootIntervalTimer.Tick();
            if enemy.shootIntervalTimer.current >= enemy.shootIntervalFrames {
                let pending = enemy.pendingShotInstruction.and_then(|offset| self.eclManager.Instruction(offset));
                if let Some(ins) = pending {
                    self.DispatchShotInstruction(enemy, &ins);
                }
                enemy.shootIntervalTimer.SetCurrent(0);
            }
        }

        if enemy.anmScripts.moveLeft < 0 {
            return;
        }
        let mut velocity = enemy.velocity.x;
        if enemy.mirrorMovementX {
            velocity = -velocity;
        }
        let direction = if velocity < -0.01 {
            ENEMY_ANM_DIRECTION_LEFT
        } else if velocity > 0.01 {
            ENEMY_ANM_DIRECTION_RIGHT
        } else {
            ENEMY_ANM_DIRECTION_IDLE
        };
        if enemy.anmDirection == direction {
            return;
        }
        let scripts = enemy.anmScripts;
        let script = match direction {
            ENEMY_ANM_DIRECTION_LEFT => scripts.moveLeft,
            ENEMY_ANM_DIRECTION_RIGHT => scripts.moveRight,
            _ => match enemy.anmDirection {
                ENEMY_ANM_DIRECTION_UNINITIALIZED => scripts.idleInitial,
                ENEMY_ANM_DIRECTION_LEFT => scripts.idleFromLeft,
                _ => scripts.idleFromRight,
            },
        };
        let bank = AnmBank(enemy);
        self.SetAnmScript(bank, &mut enemy.vm, i32::from(script));
        enemy.anmDirection = direction;
    }
}
