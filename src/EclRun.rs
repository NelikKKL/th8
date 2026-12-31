//! EclManager::RunEcl (EclRun.cpp, EclRunLow.inl, EclRunHigh.inl).
//! Opcodes that need unported systems (effects, sounds, GUI) do nothing;
//! trails are recorded in `Globals::unported`.

use crate::th08::{Globals, ANM_FILE_SLOT_ENEMY_COMMON, ANM_FILE_SLOT_ENEMY_STAGE};
use crate::EclDependencies::AnmBank;
use crate::EclManager::{EclRawInstruction, EnemyEclContext, MAX_ECL_CALL_DEPTH};
use crate::EnemyManager::{
    Enemy, EnemyChildEclBlock, ENEMY_MOVEMENT_MODE_ORBIT, ENEMY_MOVEMENT_MODE_POLAR,
};
use crate::Float3::Float3;
use crate::GameManager::MAX_POWER;
use crate::Gui::DecryptSpellName;
use crate::Global::AddNormalizeAngle;
use crate::ItemManager::{ITEM_POINT, ITEM_POWER_BIG, ITEM_POWER_SMALL, ITEM_STATE_DEFAULT};
use crate::ZunMath::VectorAngle;

/// Stops a broken script from hanging the tab. Not in the original.
const INSTRUCTION_BUDGET: u32 = 20_000;

enum Flow {
    Advance,
    Goto(usize),
    Restart,
    Terminate,
    SelectNextContext,
    CallSubroutineSlot,
}

enum ContextResult {
    Done,
    Terminate,
    Finished,
}

impl Globals {
    /// False is ZUN_ERROR: the enemy has to be removed.
    pub fn RunEcl(&mut self, enemy: &mut Enemy) -> bool {
        enemy.activeEclCallStackDepth = enemy.mainEclCallStackDepth;
        match self.RunContext(enemy, None) {
            ContextResult::Terminate => return false,
            ContextResult::Done => enemy.mainEclCallStackDepth = enemy.activeEclCallStackDepth,
            ContextResult::Finished => {}
        }

        for index in 0..4 {
            let Some(mut block) = enemy.childEclBlocks[index].take() else {
                continue;
            };
            std::mem::swap(&mut enemy.activeEclContext, &mut block.eclContext);
            std::mem::swap(&mut enemy.activeEclCallStack, &mut block.callStack);
            enemy.activeEclContext.childContextSlot = index as i32 + 1;
            enemy.activeEclCallStackDepth = block.callStackDepth;
            enemy.releasedChildContext = false;

            let result = self.RunContext(enemy, Some(index));

            block.callStackDepth = enemy.activeEclCallStackDepth;
            std::mem::swap(&mut enemy.activeEclContext, &mut block.eclContext);
            std::mem::swap(&mut enemy.activeEclCallStack, &mut block.callStack);
            enemy.activeEclCallStackDepth = enemy.mainEclCallStackDepth;

            match result {
                ContextResult::Terminate => return false,
                ContextResult::Done if !enemy.releasedChildContext => {
                    enemy.childEclBlocks[index] = Some(block);
                }
                _ => {}
            }
        }

        enemy.UpdateMovement();
        self.UpdateShotAndAnm(enemy);
        true
    }

    fn RunContext(&mut self, enemy: &mut Enemy, child: Option<usize>) -> ContextResult {
        let mut instruction = enemy.activeEclContext.currentInstr;
        // Child contexts enter at low_redispatch_instruction, which skips the
        // pending subroutine check.
        let mut atRestart = child.is_none();

        for _ in 0..INSTRUCTION_BUDGET {
            if atRestart {
                atRestart = false;
                instruction = enemy.activeEclContext.currentInstr;
                if child.is_none() && enemy.pendingEclSubroutineIndex >= 0 {
                    self.EnterSubroutine(enemy, instruction);
                    atRestart = true;
                    continue;
                }
            }

            let Some(ins) = self.eclManager.Instruction(instruction) else {
                return ContextResult::Terminate;
            };
            enemy.worldPosition = enemy.position + enemy.positionOffset;

            if enemy.activeEclContext.secondaryTime.current > 0 {
                enemy.activeEclContext.secondaryTime.Decrement(1);
                enemy.activeEclContext.time.Decrement(1);
                break;
            }
            if enemy.activeEclContext.time.current != ins.time {
                break;
            }

            let mask = self.gameManager.difficultyMask | enemy.eclDifficultyMaskOverride;
            let flow = if ins.difficultyMask & mask != mask {
                Flow::Advance
            } else {
                self.ExecuteInstruction(enemy, &ins, child)
            };
            match flow {
                Flow::Advance => instruction = ins.Next(),
                Flow::Goto(target) => instruction = target,
                Flow::Restart => {
                    instruction = enemy.activeEclContext.currentInstr;
                    atRestart = child.is_none();
                }
                Flow::Terminate => return ContextResult::Terminate,
                Flow::SelectNextContext => return ContextResult::Finished,
                Flow::CallSubroutineSlot => {
                    // Only the main context can switch; others move on and the
                    // request is taken on the next main pass.
                    if child.is_none() {
                        self.EnterSubroutine(enemy, instruction);
                        atRestart = true;
                    } else {
                        instruction = ins.Next();
                    }
                }
            }
        }

        if enemy.life > 0 {
            if let Some(index) = enemy.activeEclContext.perFrameCallback {
                let offset = enemy.activeEclContext.perFrameInstruction;
                self.CallExInstruction(index, enemy, offset);
            }
            self.RunInterpolationSlots(enemy);
        }
        enemy.activeEclContext.currentInstr = instruction;
        enemy.activeEclContext.time.Tick();
        ContextResult::Done
    }

    /// The `enter_subroutine:` label.
    fn EnterSubroutine(&mut self, enemy: &mut Enemy, instruction: usize) {
        let slot = usize::try_from(enemy.pendingEclSubroutineIndex).unwrap_or(0);
        enemy.pendingEclSubroutineIndex = -1;
        let Some(ins) = self.eclManager.Instruction(instruction) else {
            return;
        };
        enemy.activeEclContext.currentInstr = ins.Next();
        let depth = enemy.activeEclCallStackDepth.clamp(0, MAX_ECL_CALL_DEPTH as i16 - 1);
        if !enemy.disableEclCallStack {
            enemy.activeEclCallStack[depth as usize] = enemy.activeEclContext;
        }
        let subId = enemy.eclSubroutineIds.get(slot).copied().unwrap_or(-1);
        self.eclManager.CallEclSub(&mut enemy.activeEclContext, subId);
        if depth < MAX_ECL_CALL_DEPTH as i16 - 1 {
            enemy.activeEclCallStackDepth = depth + 1;
        }
    }

    fn BossSlot(&self, index: i32) -> Option<usize> {
        usize::try_from(index).ok().and_then(|i| self.enemyManager.bosses.get(i).copied().flatten())
    }

    fn LaserIndex(&self, enemy: &Enemy, slot: i32) -> Option<usize> {
        usize::try_from(slot)
            .ok()
            .and_then(|i| enemy.laserSlots.get(i).copied().flatten())
            .filter(|&laser| laser < self.bulletManager.lasers.len())
    }

    fn SpawnFamiliar(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction) {
        if enemy.life <= 0 || enemy.suppressDeathEffects {
            self.enemyManager.lastSpawnFailed = true;
            return;
        }
        let x = self.ReadFloat(enemy, ins, 1);
        let y = self.ReadFloat(enemy, ins, 2);
        let mut position = Float3::new(x, y, 0.0);
        if ins.opcode == 91 {
            position += enemy.worldPosition;
        }
        let subId = self.eclManager.ReadInt(ins.Operand(0));
        let life = self.ReadInt(enemy, ins, 3);
        let item = self.ReadInt(enemy, ins, 4);
        let score = self.ReadInt(enemy, ins, 5);
        let Some(slot) = self.SpawnEnemy2(subId, position, life, item, score, &enemy.activeEclContext) else {
            return;
        };
        let youkai = self.player.IsYoukai();
        let parent = enemy.enemyIndex;
        self.enemyManager.attachCounter = self.enemyManager.attachCounter.wrapping_add(1);
        let sequence = self.enemyManager.attachCounter;
        if let Some(Some(child)) = self.enemyManager.enemies.get_mut(slot) {
            child.attachSequence = sequence;
            child.linkedChild = true;
            child.collision = false;
            child.parentEnemy = Some(parent);
            if ins.opcode == 92 {
                child.positionOffset = enemy.position;
                child.worldPosition = child.positionOffset + child.position;
                child.inheritParentPosition = true;
            } else {
                child.youkaiAligned = youkai;
                child.drawGroup = if youkai { 0 } else { 2 };
            }
            enemy.linkedChildCount += 1;
        }
    }

    fn ExecuteInstruction(&mut self, enemy: &mut Enemy, ins: &EclRawInstruction, child: Option<usize>) -> Flow {
        let g = self;

        // Operands resolved through their flag bit.
        macro_rules! int {
            ($n:expr) => {
                g.ReadInt(enemy, ins, $n)
            };
        }
        macro_rules! float {
            ($n:expr) => {
                g.ReadFloat(enemy, ins, $n)
            };
        }
        macro_rules! raw {
            ($n:expr) => {
                g.eclManager.ReadInt(ins.Operand($n))
            };
        }
        macro_rules! byte {
            ($n:expr) => {
                g.eclManager.ReadByte(ins.Operand(0) + $n)
            };
        }
        macro_rules! set_int {
            ($n:expr, $value:expr) => {{
                let value = $value;
                g.WriteInt(enemy, ins, $n, value);
            }};
        }
        macro_rules! set_float {
            ($n:expr, $value:expr) => {{
                let value = $value;
                g.WriteFloat(enemy, ins, $n, value);
            }};
        }
        // `*var(0) op= value(1)`
        macro_rules! int_assign {
            ($op:ident) => {{
                let left = g.PeekInt(enemy, ins, 0);
                let right = int!(1);
                set_int!(0, left.$op(right));
            }};
        }
        macro_rules! int_binary {
            ($op:ident) => {{
                let left = int!(1);
                let right = int!(2);
                set_int!(0, left.$op(right));
            }};
        }
        // Division by zero crashes the original; here it yields 0.
        macro_rules! int_assign_checked {
            ($op:ident) => {{
                let left = g.PeekInt(enemy, ins, 0);
                let right = int!(1);
                set_int!(0, left.$op(right).unwrap_or(0));
            }};
        }
        macro_rules! int_binary_checked {
            ($op:ident) => {{
                let left = int!(1);
                let right = int!(2);
                set_int!(0, left.$op(right).unwrap_or(0));
            }};
        }
        macro_rules! float_assign {
            ($op:tt) => {{
                let left = g.PeekFloat(enemy, ins, 0);
                let right = float!(1);
                set_float!(0, left $op right);
            }};
        }
        macro_rules! float_binary {
            ($op:tt) => {{
                let left = float!(1);
                let right = float!(2);
                set_float!(0, left $op right);
            }};
        }
        macro_rules! jump {
            ($time:expr, $offset:expr) => {{
                enemy.activeEclContext.time.current = raw!($time);
                return Flow::Goto(ins.offset.wrapping_add(raw!($offset) as usize));
            }};
        }
        macro_rules! jump_if {
            ($condition:expr) => {
                if $condition {
                    jump!(2, 3);
                }
            };
        }

        match ins.opcode {
            // TERMINATE
            1 => return Flow::Terminate,
            // SET_SECONDARY_TIME
            2 => {
                let value = int!(0);
                enemy.activeEclContext.secondaryTime.SetCurrent(value);
            }
            // JUMP, JUMP_DEC
            4 => jump!(0, 1),
            5 => {
                let value = g.PeekInt(enemy, ins, 2).wrapping_sub(1);
                set_int!(2, value);
                if int!(2) > 0 {
                    jump!(0, 1);
                }
            }
            6 => set_int!(0, int!(1)),
            7 => set_float!(0, float!(1)),
            // Random sign
            8 => {
                let sign = if g.anmManager.rng.GetRandomU16() & 1 != 0 { 1 } else { -1 };
                set_int!(0, int!(1).wrapping_mul(sign));
            }
            9 => {
                let sign = if g.anmManager.rng.GetRandomU16() & 1 != 0 { 1.0 } else { -1.0 };
                set_float!(0, float!(1) * sign);
            }
            10 => int_assign!(wrapping_add),
            11 => int_assign!(wrapping_sub),
            12 => int_assign!(wrapping_mul),
            13 => int_assign_checked!(checked_div),
            14 => int_assign_checked!(checked_rem),
            15 => float_assign!(+),
            16 => float_assign!(-),
            17 => float_assign!(*),
            18 => float_assign!(/),
            19 => {
                let left = float!(0);
                let right = float!(1);
                set_float!(0, left % right);
            }
            20 => int_binary!(wrapping_add),
            21 => int_binary!(wrapping_sub),
            22 => int_binary!(wrapping_mul),
            23 => int_binary_checked!(checked_div),
            24 => int_binary_checked!(checked_rem),
            25 => float_binary!(+),
            26 => float_binary!(-),
            27 => float_binary!(*),
            28 => float_binary!(/),
            29 => float_binary!(%),
            30 => set_int!(0, g.PeekInt(enemy, ins, 0).wrapping_add(1)),
            31 => set_int!(0, g.PeekInt(enemy, ins, 0).wrapping_sub(1)),
            32 => set_float!(0, float!(1).sin()),
            33 => set_float!(0, float!(1).cos()),
            // POINT_ANGLE, NORMALIZE_ANGLE
            34 => {
                let y = float!(4) - float!(2);
                let x = float!(3) - float!(1);
                set_float!(0, VectorAngle(y, x));
            }
            35 => g.ApplyInterpolationOperation(enemy, ins),
            36 => g.InstallInterpolationSlot(enemy, ins),
            37 => set_float!(0, AddNormalizeAngle(float!(0), 0.0)),
            // POLAR_TO_CARTESIAN, POINT_DISTANCE
            38 => {
                let angle = AddNormalizeAngle(float!(2), 0.0);
                let magnitude = float!(3);
                set_float!(0, angle.cos() * magnitude);
                set_float!(1, angle.sin() * magnitude);
            }
            39 => {
                let x = float!(1) - float!(3);
                let y = float!(2) - float!(4);
                set_float!(0, (x * x + y * y).sqrt());
            }
            40 => jump_if!(int!(0) == int!(1)),
            41 => jump_if!(float!(0) == float!(1)),
            42 => jump_if!(int!(0) != int!(1)),
            43 => jump_if!(float!(0) != float!(1)),
            44 => jump_if!(int!(0) < int!(1)),
            45 => jump_if!(float!(0) < float!(1)),
            46 => jump_if!(int!(0) <= int!(1)),
            47 => jump_if!(float!(0) <= float!(1)),
            48 => jump_if!(int!(0) > int!(1)),
            49 => jump_if!(float!(0) > float!(1)),
            50 => jump_if!(int!(0) >= int!(1)),
            51 => jump_if!(float!(0) >= float!(1)),
            // CALL, RETURN
            52 => {
                let subId = raw!(0);
                g.CallSubOnEnemy(enemy, ins, subId);
                return Flow::Restart;
            }
            53 => {
                enemy.activeEclCallStackDepth -= 1;
                if enemy.activeEclCallStackDepth < 0 {
                    // A child context that returns is finished.
                    return if child.is_some() {
                        enemy.releasedChildContext = true;
                        Flow::SelectNextContext
                    } else {
                        Flow::Terminate
                    };
                }
                let depth = (enemy.activeEclCallStackDepth as usize).min(MAX_ECL_CALL_DEPTH - 1);
                enemy.activeEclContext = enemy.activeEclCallStack[depth];
                return Flow::Restart;
            }
            // Main ANM and movement scripts, from either bank
            54 | 58 => {
                enemy.alternateAnmBank = ins.opcode == 58;
                let bank = AnmBank(enemy);
                let script = int!(0);
                g.SetAnmScript(bank, &mut enemy.vm, script);
            }
            55 | 59 => {
                let first = int!(0);
                let mut scripts = [0; 6];
                for (n, script) in scripts.iter_mut().enumerate() {
                    *script = first.wrapping_add(n as i32);
                }
                g.SetPrimaryAnmScripts(enemy, scripts);
                enemy.alternateAnmBank = ins.opcode == 59;
            }
            56 | 60 => {
                let mut scripts = [0; 6];
                for (n, script) in scripts.iter_mut().enumerate() {
                    *script = int!(n);
                }
                g.SetPrimaryAnmScripts(enemy, scripts);
                enemy.alternateAnmBank = ins.opcode == 60;
            }
            57 => {
                g.SetExtraAnmScript(enemy, ins);
                enemy.alternateAnmBank = false;
            }
            61 => {
                enemy.alternateAnmBank = true;
                g.SetExtraAnmScript(enemy, ins);
            }
            62 => {
                let bank = if enemy.alternateAnmBank { ANM_FILE_SLOT_ENEMY_STAGE } else { ANM_FILE_SLOT_ENEMY_COMMON };
                let script = i32::from(enemy.anmScripts.special);
                g.SetAnmScript(bank, &mut enemy.vm, script);
            }
            // SET_POSITION, MOVE_TO
            63 => {
                enemy.position.x = float!(0);
                enemy.position.y = float!(1);
                enemy.position.z = 0.0;
                enemy.ClampPosition();
            }
            64 => g.ConfigureRelativeMotion(enemy, ins),
            65 => {
                enemy.movementAngle = AddNormalizeAngle(float!(0), 0.0);
                enemy.speed = float!(1);
                enemy.movementMode = ENEMY_MOVEMENT_MODE_POLAR;
                enemy.movementDuration = 0;
                enemy.movementTimer.SetCurrent(0);
            }
            66 => {
                if int!(0) <= 0 {
                    enemy.movementAngle = AddNormalizeAngle(float!(2), 0.0);
                    enemy.speed = float!(3);
                    enemy.movementMode = ENEMY_MOVEMENT_MODE_POLAR;
                    enemy.movementDuration = 0;
                    enemy.movementTimer.SetCurrent(0);
                } else {
                    g.ConfigurePolarMotion(enemy, ins);
                }
            }
            67 => g.BeginBoundaryAwareMove(enemy, ins),
            178 => g.ApplyRandomBiasedMove(enemy, ins),
            68 => {
                let aim = g.player.AngleToPoint(&enemy.position);
                enemy.movementAngle = AddNormalizeAngle(float!(0), aim);
                enemy.speed = float!(1);
            }
            69 => {
                if int!(0) <= 0 {
                    let aim = g.player.AngleToPoint(&enemy.position);
                    enemy.movementAngle = AddNormalizeAngle(float!(2), aim);
                    enemy.speed = float!(3);
                    enemy.movementMode = ENEMY_MOVEMENT_MODE_POLAR;
                    let duration = int!(0);
                    enemy.movementDuration = duration;
                    enemy.movementTimer.SetCurrent(duration);
                } else {
                    g.ConfigurePolarMotion(enemy, ins);
                }
            }
            70 => {
                enemy.angularVelocity = float!(0);
                enemy.movementMode = ENEMY_MOVEMENT_MODE_POLAR;
            }
            71 => {
                enemy.acceleration = float!(0);
                enemy.movementMode = ENEMY_MOVEMENT_MODE_POLAR;
            }
            // Orbits
            72 => {
                let duration = int!(0);
                enemy.movementDuration = duration;
                enemy.movementTimer.SetCurrent(duration);
                enemy.movementInterpolationOrigin.x = float!(1);
                enemy.movementInterpolationOrigin.y = float!(2);
                enemy.orbitAngle = float!(3);
                enemy.orbitAngularVelocity = float!(4);
                enemy.orbitRadius = float!(5);
                enemy.radialVelocity = float!(6);
                enemy.movementMode = ENEMY_MOVEMENT_MODE_ORBIT;
            }
            73 => {
                let duration = int!(0);
                enemy.movementDuration = duration;
                enemy.movementTimer.SetCurrent(duration);
                enemy.movementInterpolationOrigin = enemy.position;
                enemy.orbitAngle = float!(1);
                enemy.orbitAngularVelocity = float!(2);
                enemy.orbitRadius = 0.0;
                enemy.radialVelocity = float!(3);
                enemy.movementMode = ENEMY_MOVEMENT_MODE_ORBIT;
            }
            74 => {
                let duration = int!(0);
                enemy.movementDuration = duration;
                enemy.movementTimer.SetCurrent(duration);
                enemy.orbitAngularVelocity = float!(1);
                enemy.radialVelocity = float!(2);
                enemy.movementMode = ENEMY_MOVEMENT_MODE_ORBIT;
            }
            75 => {
                enemy.movementBounds.lower.x = float!(0);
                enemy.movementBounds.lower.y = float!(1);
                enemy.movementBounds.upper.x = float!(2);
                enemy.movementBounds.upper.y = float!(3);
                enemy.clampPosition = true;
            }
            76 => enemy.clampPosition = false,
            77 => {
                enemy.hitboxDimensions.x = float!(0);
                enemy.hitboxDimensions.y = float!(1);
            }
            78 => {
                enemy.secondaryHitboxDimensions.x = float!(0);
                enemy.secondaryHitboxDimensions.y = float!(1);
            }
            // Interaction flags: set, disable, enable
            79 => {
                let bits = int!(0);
                enemy.acceptsDamage = bits & 1 == 0;
                enemy.collision = bits & 2 == 0;
                enemy.damageable = bits & 4 == 0;
                enemy.noSprite = bits & 8 != 0;
                enemy.allowOffscreen = bits & 16 != 0;
                enemy.noDeath = bits & 32 != 0;
            }
            80 | 81 => {
                let bits = int!(0);
                let enable = ins.opcode == 81;
                if bits & 1 != 0 {
                    enemy.acceptsDamage = enable;
                }
                if bits & 2 != 0 {
                    enemy.collision = enable;
                }
                if bits & 4 != 0 {
                    enemy.damageable = enable;
                }
                if bits & 8 != 0 {
                    enemy.noSprite = !enable;
                }
                if bits & 16 != 0 {
                    enemy.allowOffscreen = !enable;
                }
                if bits & 32 != 0 {
                    enemy.noDeath = !enable;
                }
            }
            82 => {
                let distance = float!(0);
                enemy.minimumPlayerDistanceSquared = distance * distance;
            }
            // Reading and writing another enemy (a boss)
            86 => {
                let mut value = raw!(1);
                if ins.IsVar(1) {
                    let index = int!(2);
                    if index >= 0 {
                        match g.BossSlot(index) {
                            Some(slot) if slot != enemy.enemyIndex => {
                                if let Some(other) = g.enemyManager.enemies[slot].take() {
                                    value = g.ResolveInt(&other, value);
                                    g.enemyManager.enemies[slot] = Some(other);
                                }
                            }
                            _ => value = g.ResolveInt(enemy, value),
                        }
                    }
                }
                set_int!(0, value);
            }
            87 => {
                let index = int!(2);
                if let Some(slot) = g.BossSlot(index) {
                    let mut value = g.eclManager.ReadFloat(ins.Operand(1));
                    if ins.IsVar(1) {
                        if slot == enemy.enemyIndex {
                            value = g.ResolveFloat(enemy, value);
                        } else if let Some(other) = g.enemyManager.enemies[slot].take() {
                            value = g.ResolveFloat(&other, value);
                            g.enemyManager.enemies[slot] = Some(other);
                        }
                    }
                    set_float!(0, value);
                }
            }
            88 => {
                let index = int!(0);
                let subId = raw!(1);
                if let Some(slot) = g.BossSlot(index) {
                    if slot != enemy.enemyIndex {
                        if let Some(mut other) = g.enemyManager.enemies[slot].take() {
                            if let Some(current) = g.eclManager.Instruction(other.activeEclContext.currentInstr) {
                                g.CallSubOnEnemy(&mut other, &current, subId);
                            }
                            g.enemyManager.enemies[slot] = Some(other);
                        }
                    }
                }
            }
            89 => {
                let index = int!(0);
                let subId = int!(1) as i16;
                if let Some(slot) = g.BossSlot(index) {
                    if slot == enemy.enemyIndex {
                        enemy.pendingEclSubroutineIndex = subId;
                    } else if let Some(other) = g.enemyManager.enemies[slot].as_mut() {
                        other.pendingEclSubroutineIndex = subId;
                    }
                }
            }
            90..=92 => g.SpawnFamiliar(enemy, ins),
            // Spawn enemies: {sub, x, y, z, life, item, score}
            93 | 94 => {
                if enemy.life > 0 {
                    let subId = raw!(0);
                    let mut position = Float3::new(float!(1), float!(2), float!(3));
                    if ins.opcode == 94 {
                        position += enemy.position;
                    }
                    let life = int!(4);
                    let item = int!(5);
                    let score = int!(6);
                    g.SpawnEnemy2(subId, position, life, item, score, &enemy.activeEclContext);
                }
            }
            95 => g.KillAllNonBossEnemies(Some(&mut *enemy)),
            // SHOOT_*
            96..=104 => {
                if enemy.life > 0 {
                    if enemy.deferBulletPattern {
                        enemy.pendingShotInstruction = Some(ins.offset);
                    } else {
                        g.DispatchShotInstruction(enemy, ins);
                    }
                }
            }
            105 | 106 => {
                let mut frames = int!(0);
                if frames != 0 {
                    frames = frames.wrapping_add(g.gameManager.ScaleIntBasedOnRank(frames / 5, -frames / 5));
                }
                enemy.shootIntervalFrames = frames;
                let start = if ins.opcode == 106 && frames > 0 {
                    g.anmManager.rng.GetRandomU32InRange(frames as u32) as i32
                } else {
                    0
                };
                enemy.shootIntervalTimer.SetCurrent(start);
            }
            107 => enemy.deferBulletPattern = true,
            108 => enemy.deferBulletPattern = false,
            109 => {
                enemy.bulletSpawnDescriptor.position = enemy.position + enemy.shootOffset;
                g.SpawnBulletPattern(&mut enemy.bulletSpawnDescriptor);
            }
            110 => {
                enemy.shootOffset.x = float!(0);
                enemy.shootOffset.y = float!(1);
                enemy.shootOffset.z = 0.0;
            }
            // SET_BULLET_TRANSFORM
            111 => {
                let index = int!(0);
                let kind = int!(1) as u32;
                let allowWhileActive = int!(2);
                let int0 = int!(3);
                let int1 = int!(4);
                let float0 = float!(5);
                let float1 = float!(6);
                let records = &mut enemy.bulletSpawnDescriptor.transforms;
                if let Some(record) = usize::try_from(index).ok().and_then(|i| records.get_mut(i)) {
                    record.kind = kind;
                    record.allowWhileActive = allowWhileActive;
                    record.int0 = int0;
                    record.int1 = int1;
                    record.float0 = float0;
                    record.float1 = float1;
                }
            }
            112 => g.RemoveAllBullets(1),
            113 => {
                let spawnSound = int!(0);
                let descriptor = &mut enemy.bulletSpawnDescriptor;
                if spawnSound >= 0 {
                    descriptor.spawnSound = spawnSound;
                    descriptor.transformFlags |= 0x200;
                } else {
                    descriptor.transformFlags &= !0x200;
                }
                enemy.bulletSpawnDescriptor.transformSound = int!(1);
            }
            // CREATE_LASER, CREATE_LASER_AIMED
            114 | 115 => {
                let types = raw!(0);
                let mut color = types >> 16;
                if ins.IsVar(1) {
                    color = g.ResolveInt(enemy, color);
                }
                // The i16 pair has its own flag bits, so the bit is one ahead
                // of the operand index.
                let mut floats = [0f32; 6];
                for (n, value) in floats.iter_mut().enumerate() {
                    let raw = g.eclManager.ReadFloat(ins.Operand(1 + n));
                    *value = if ins.IsVar(2 + n) { g.ResolveFloat(enemy, raw) } else { raw };
                }
                let mut ints = [0i32; 3];
                for (n, value) in ints.iter_mut().enumerate() {
                    let raw = g.eclManager.ReadInt(ins.Operand(7 + n));
                    *value = if ins.IsVar(8 + n) { g.ResolveInt(enemy, raw) } else { raw };
                }
                let [angle, speed, startOffset, endOffset, startLength, width] = floats;
                let [startTime, duration, despawnDuration] = ints;
                let descriptor = &mut enemy.laserSpawnDescriptor;
                descriptor.position = enemy.worldPosition + enemy.shootOffset;
                descriptor.bulletType = types as i16;
                descriptor.color = color as i16;
                descriptor.angle = angle;
                descriptor.speed1 = speed;
                descriptor.laserStartOffset = startOffset;
                descriptor.laserEndOffset = endOffset;
                descriptor.laserStartLength = startLength;
                descriptor.laserWidth = width;
                descriptor.laserStartTime = startTime;
                descriptor.laserDuration = duration;
                descriptor.laserDespawnDuration = despawnDuration;
                descriptor.laserHitboxStartTime = raw!(10);
                descriptor.laserHitboxEndDelay = raw!(11);
                descriptor.transformFlags = raw!(12) as u32;
                descriptor.aimMode = if ins.opcode == 115 { 0 } else { 1 };
                let laser = g.SpawnLaserPattern(&enemy.laserSpawnDescriptor);
                if let Some(target) = usize::try_from(enemy.selectedLaserSlot)
                    .ok()
                    .and_then(|i| enemy.laserSlots.get_mut(i))
                {
                    *target = laser;
                }
            }
            116 => enemy.selectedLaserSlot = int!(0),
            117 | 118 | 167 => {
                let slot = int!(0);
                let value = float!(1);
                if let Some(i) = g.LaserIndex(enemy, slot) {
                    let position = g.bulletManager.lasers[i].position;
                    let aim = g.player.AngleToPoint(&position);
                    let laser = &mut g.bulletManager.lasers[i];
                    laser.angle = match ins.opcode {
                        117 => AddNormalizeAngle(laser.angle, value),
                        118 => aim + value,
                        _ => value,
                    };
                }
            }
            119 => {
                let slot = int!(0);
                let offset = Float3::new(float!(1), float!(2), float!(3));
                if let Some(i) = g.LaserIndex(enemy, slot) {
                    g.bulletManager.lasers[i].position = offset + enemy.worldPosition;
                }
            }
            120 => {
                let slot = int!(0);
                let active = g.LaserIndex(enemy, slot).is_some_and(|i| g.bulletManager.lasers[i].inUse);
                enemy.activeEclContext.extraIntVariables[2] = i32::from(active);
            }
            121 => {
                let slot = int!(0);
                if let Some(i) = g.LaserIndex(enemy, slot) {
                    g.bulletManager.lasers[i].Cancel();
                }
            }
            // START_SPELL, END_SPELL
            122 => {
                g.RemoveAllBullets(1);
                enemy.ResetBulletRankInfluence();
                g.spellcardActive = true;
                g.spellcardNumber = i32::from(g.eclManager.ReadU16(ins.offset + 0x0e));
                g.gui.spellName = DecryptSpellName(&g.eclManager.data, ins.offset + 0x14);
            }
            123 => {
                if g.spellcardActive {
                    g.spellcardActive = false;
                    g.DespawnBullets(8000);
                    // The spell's owner is a boss, so it survives this.
                    g.KillAllNonBossEnemies(Some(&mut *enemy));
                }
                enemy.timeoutSpell = false;
            }
            125 => {
                enemy.pendingEclSubroutineIndex = int!(0) as i16;
                return Flow::CallSubroutineSlot;
            }
            126 => {
                let subId = int!(0) as i16;
                let slot = int!(1);
                if let Some(target) = usize::try_from(slot).ok().and_then(|i| enemy.eclSubroutineIds.get_mut(i)) {
                    *target = subId;
                }
            }
            // SET_BOSS
            127 => {
                let index = int!(0);
                if index >= 0 {
                    if let Some(boss) = g.enemyManager.bosses.get_mut(index as usize) {
                        *boss = Some(enemy.enemyIndex);
                    }
                    if index == 0 {
                        g.bossPresent = true;
                    }
                    enemy.boss = true;
                    enemy.bossSlot = index as u8;
                    enemy.minimumPlayerDistanceSquared = 0.0;
                } else {
                    if enemy.bossSlot < 4 {
                        g.bossPresent = false;
                    }
                    if let Some(boss) = g.enemyManager.bosses.get_mut(usize::from(enemy.bossSlot)) {
                        *boss = None;
                    }
                    enemy.boss = false;
                }
            }
            129 => enemy.deathMode = byte!(0) & 7,
            130 => enemy.deathCallbackSubId = g.eclManager.ReadU16(ins.Operand(0)) as i16,
            131 => {
                let life = int!(0);
                enemy.phaseStartingLife = life;
                enemy.life = life;
                enemy.maxLife = life;
            }
            132 => {
                let value = int!(0);
                enemy.bossTimer.SetCurrent(value);
            }
            133 => {
                let index = int!(0);
                let threshold = int!(1);
                let subId = int!(2);
                if let Some(i) = usize::try_from(index).ok().filter(|&i| i < 4) {
                    enemy.lifeCallbackThresholds[i] = threshold;
                    enemy.lifeCallbackSubIds[i] = subId;
                }
            }
            134 => {
                enemy.timerCallbackThresholdFrames = int!(0);
                enemy.timerCallbackSubId = int!(1);
                enemy.bossTimer.SetCurrent(0);
            }
            // SET_CHILD_ECL
            135 => {
                let index = int!(0);
                let subId = int!(1);
                if let Some(i) = usize::try_from(index).ok().filter(|&i| i < 4) {
                    if child == Some(i) {
                        enemy.releasedChildContext = true;
                    }
                    enemy.childEclBlocks[i] = None;
                    if subId >= 0 {
                        let mut context = EnemyEclContext::default();
                        g.eclManager.CallEclSub(&mut context, subId as i16);
                        context.CopyVariables(&enemy.activeEclContext);
                        enemy.childEclBlocks[i] = Some(Box::new(EnemyChildEclBlock {
                            subId,
                            callStackDepth: 0,
                            eclContext: context,
                            callStack: vec![EnemyEclContext::default(); MAX_ECL_CALL_DEPTH],
                        }));
                    }
                }
            }
            // Ex instructions (EclExIns.cpp)
            136 => {
                let index = int!(0);
                g.CallExInstruction(index, enemy, ins.offset);
            }
            137 => {
                let index = int!(0);
                enemy.activeEclContext.perFrameCallback = (0..32).contains(&index).then_some(index);
                enemy.activeEclContext.perFrameInstruction = ins.offset;
            }
            138 => {
                enemy.deathAnm1 = byte!(0) as i8;
                enemy.deathAnm2 = byte!(1);
                enemy.deathAnm3 = byte!(2);
            }
            141 => {
                let itemType = int!(0);
                g.SpawnItem(enemy.position, itemType, ITEM_STATE_DEFAULT);
            }
            // DROP_POWER_OR_POINT_ITEMS, DROP_POINT_ITEMS
            142 | 168 => {
                let count = int!(0).clamp(0, 256);
                for i in 0..count {
                    let position = g.ScatteredPosition(enemy.position);
                    let itemType = if ins.opcode == 168 || g.gameManager.power >= MAX_POWER {
                        ITEM_POINT
                    } else if i != 0 {
                        ITEM_POWER_SMALL
                    } else {
                        ITEM_POWER_BIG
                    };
                    g.SpawnItem(position, itemType, ITEM_STATE_DEFAULT);
                }
            }
            143 => enemy.itemDropType = int!(0),
            144 => {
                enemy.pointItemDropCount = int!(0);
                enemy.powerOrPointItemDropCount = int!(1);
            }
            145 => enemy.rotateAnmWithMovement = byte!(0) != 0,
            146 => {
                let value = int!(0);
                enemy.activeEclContext.time.Add(value);
            }
            149 => enemy.vm.pendingInterrupt = int!(0) as i16,
            150 => {
                let index = raw!(0);
                let interrupt = g.eclManager.ReadU16(ins.Operand(0) + 4) as i16;
                if let Some(vm) = usize::try_from(index).ok().and_then(|i| enemy.secondaryVms.get_mut(i)) {
                    vm.pendingInterrupt = interrupt;
                }
            }
            151 => enemy.disableEclCallStack = byte!(0) != 0,
            152 => {
                enemy.bulletRankInfluence.speedLow = float!(0);
                enemy.bulletRankInfluence.speedHigh = float!(1);
                enemy.bulletRankInfluence.count1Low = int!(2) as i16;
                enemy.bulletRankInfluence.count1High = int!(3) as i16;
                enemy.bulletRankInfluence.count2Low = int!(4) as i16;
                enemy.bulletRankInfluence.count2High = int!(5) as i16;
            }
            153 => {
                enemy.timerCallbackSubId = i32::from(enemy.deathCallbackSubId);
                enemy.bossTimer.SetCurrent(0);
            }
            154 => enemy.laserSlots = [None; 32],
            155 => enemy.timeoutSpell = byte!(0) != 0,
            156 => {
                enemy.specialInteraction = byte!(0) != 0;
                enemy.drawGroup = 2;
            }
            157 => {
                g.unported.insert((ins.opcode, 0));
            }
            159 => enemy.drawGroup = int!(0) as u8,
            160 => enemy.damageReductionTimer = int!(0),
            161 => {
                let radius = float!(0);
                g.RemoveBulletsInRadius(&enemy.worldPosition, radius);
            }
            162 => g.RemoveAllBullets(4),
            163 => g.enemyManager.opcode163Value = int!(0),
            165 => enemy.vm.rotation.z = float!(0),
            166 => {
                let angle = float!(2);
                let magnitude = float!(3);
                set_float!(1, angle.sin() * magnitude);
                set_float!(0, angle.cos() * magnitude);
            }
            // RANDOM_HORIZONTAL_ANGLE
            169 => {
                let x = enemy.position.x;
                let angle = if (g.player.position.x < x && 96.0 < x) || 288.0 < x {
                    AddNormalizeAngle(g.anmManager.rng.GetRandomF32InRange(1.5707964) + 2.3561945, 0.0)
                } else {
                    g.anmManager.rng.GetRandomF32InRange(1.5707964) - 0.78539819
                };
                set_float!(0, angle);
            }
            170..=172 => {
                let slot = int!(0);
                let flag = if ins.opcode == 170 { int!(1) } else { 0 };
                let first = if ins.opcode == 170 { 0.0 } else { float!(1) };
                let second = if ins.opcode == 172 { float!(2) } else { 0.0 };
                if let Some(i) = g.LaserIndex(enemy, slot) {
                    let laser = &mut g.bulletManager.lasers[i];
                    match ins.opcode {
                        170 => laser.hideCapDuringStartup = flag as u8,
                        171 => laser.startLength = first,
                        _ => {
                            laser.startOffset = first;
                            laser.endOffset = second;
                        }
                    }
                }
            }
            173 => enemy.pauseTimer = int!(0) != 0,
            175 => g.enemyManager.suppressTimelineSpawns = int!(0),
            176 => enemy.pauseTimer = true,
            177 => enemy.phaseStartingLife = int!(0),
            182 => enemy.extraVmFixedOffset = int!(0) != 0,
            183 => enemy.noDamageDuringStop = int!(0) != 0,
            _ => {}
        }
        Flow::Advance
    }
}
