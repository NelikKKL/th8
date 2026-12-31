//! EclTimeline::Run (EnemyTimeline.cpp).

use crate::th08::Globals;
use crate::Float3::Float3;
use crate::Supervisor::ZunTimer;

#[derive(Clone, Copy, Default)]
pub struct EclTimeline {
    pub timer: ZunTimer,
    /// File offset of the next instruction; 0 until the first run.
    pub instruction: usize,
}

impl Globals {
    pub fn EclTimeline_Run(&mut self, index: usize) {
        let mut timer = self.enemyManager.timelines[index].timer;
        let mut instruction = self.enemyManager.timelines[index].instruction;

        for _ in 0..10_000 {
            if instruction + 8 > self.eclManager.data.len() {
                break;
            }
            let time = self.eclManager.ReadInt(instruction);
            if time < 0 {
                break;
            }
            if timer.current == time {
                let opcode = self.eclManager.ReadU16(instruction + 4) as i16;
                let difficultyMask = self.eclManager.ReadByte(instruction + 7);
                if difficultyMask & self.gameManager.difficultyMask != 0
                    && !self.TimelineOpcode(opcode, instruction + 8, &mut timer)
                {
                    break;
                }
            } else if timer.current < time {
                break;
            }
            let size = usize::from(self.eclManager.ReadByte(instruction + 6));
            if size == 0 {
                break;
            }
            instruction += size;
        }

        timer.Tick();
        self.enemyManager.timelines[index] = EclTimeline { timer, instruction };
    }

    /// Returns false to stay on this instruction until the next frame.
    fn TimelineOpcode(&mut self, opcode: i16, args: usize, timer: &mut ZunTimer) -> bool {
        let mut a = [0i32; 7];
        let mut f = [0f32; 7];
        for n in 0..7 {
            a[n] = self.eclManager.ReadInt(args + n * 4);
            f[n] = self.eclManager.ReadFloat(args + n * 4);
        }
        let mirrored = matches!(opcode, 1 | 4 | 5 | 12);
        let spawnAllowed = !self.bossPresent && self.enemyManager.suppressTimelineSpawns == 0;

        match opcode {
            0 | 1 if spawnAllowed => {
                self.SpawnEnemy1(a[0], Float3::new(f[1], f[2], 0.0), a[3], a[4], a[5], mirrored);
            }
            15 => {
                self.SpawnEnemy1(a[0], Float3::new(f[1], f[2], 0.0), a[3], a[4], a[5], false);
            }
            11 | 12 if spawnAllowed => {
                let slot = self.SpawnEnemy1(a[0], Float3::new(f[1], f[2], 0.0), a[3], -1, a[6], mirrored);
                if let Some(Some(enemy)) = slot.map(|slot| self.enemyManager.enemies[slot].as_mut()) {
                    enemy.pointItemDropCount = a[4];
                    enemy.powerOrPointItemDropCount = a[5];
                }
            }
            2 | 4 if spawnAllowed => {
                let x = self.anmManager.rng.GetRandomF32InRange(f[2] - f[1]) + f[1];
                self.SpawnEnemy1(a[0], Float3::new(x, f[3], 0.0), a[4], a[5], a[6], mirrored);
            }
            3 | 5 if spawnAllowed => {
                let x = self.anmManager.rng.GetRandomF32InRange(384.0);
                self.SpawnEnemy1(a[0], Float3::new(x, f[1], 0.0), a[2], a[3], a[4], mirrored);
            }
            // START_MESSAGE, WAIT_FOR_MESSAGE
            6 => self.MsgRead(a[0]),
            7 => {
                if self.gui.MsgWait() {
                    timer.Decrement(1);
                    return false;
                }
            }
            8 => {
                let boss = usize::try_from(a[0]).ok().and_then(|i| self.enemyManager.bosses.get(i).copied().flatten());
                if let Some(Some(enemy)) = boss.map(|slot| self.enemyManager.enemies[slot].as_mut()) {
                    enemy.pendingEclSubroutineIndex = a[1] as i16;
                }
            }
            10 => {
                let boss = usize::try_from(a[0]).ok().and_then(|i| self.enemyManager.bosses.get(i).copied().flatten());
                if boss.is_some_and(|slot| self.enemyManager.enemies[slot].is_some()) {
                    timer.Decrement(1);
                    return false;
                }
            }
            13 => {
                let mut matchCount = 0;
                for slot in &mut self.enemyManager.timelineEventSlots {
                    if *slot == a[0] {
                        matchCount += 1;
                        *slot = -1;
                    }
                }
                if matchCount == 0 {
                    timer.Decrement(1);
                    return false;
                }
            }
            // Fills every free slot, as the original loop does.
            14 => {
                for slot in &mut self.enemyManager.timelineEventSlots {
                    if *slot < 0 {
                        *slot = a[0];
                    }
                }
            }
            _ => {}
        }
        true
    }
}
