//! EnemyManager::OnUpdate (EnemyManagerUpdate.cpp).

use crate::th08::{DrawList, Globals};
use crate::EnemyManager::{Enemy, MAX_ENEMIES};
use crate::Float3::Float3;
use crate::ItemManager::{ITEM_STATE_AUTOCOLLECT, ITEM_TIME};
use crate::Player::PLAYER_STATE_ALIVE;
use crate::ZunColor::{COLOR_A, COLOR_B, COLOR_G, COLOR_R};

fn UpdateWorldPosition(enemy: &mut Enemy) {
    enemy.worldPosition = enemy.position + enemy.positionOffset;
    enemy.worldPosition.z = 0.0;
}

impl Globals {
    pub fn EnemyManager_OnUpdate(&mut self) {
        let timelineCount = self.eclManager.timelineOffsets.len().min(self.enemyManager.timelines.len());
        for index in 0..timelineCount {
            if self.enemyManager.timelines[index].instruction == 0 {
                self.enemyManager.timelines[index].instruction = self.eclManager.timelineOffsets[index];
            }
            self.EclTimeline_Run(index);
        }

        self.enemyManager.activeEnemyCount = 0;
        for index in 0..MAX_ENEMIES {
            let Some(mut enemy) = self.enemyManager.enemies[index].take() else {
                continue;
            };
            if self.UpdateEnemy(&mut enemy) && enemy.active {
                self.enemyManager.enemies[index] = Some(enemy);
            } else {
                self.enemyManager.occupied[index] = false;
                if self.player.optionHomingTarget == Some(index) {
                    self.player.optionHomingTarget = None;
                }
            }
        }
    }

    /// One iteration of the enemy loop. False removes the enemy.
    fn UpdateEnemy(&mut self, enemy: &mut Enemy) -> bool {
        let mut damageOccurred = false;

        if enemy.suppressDeathEffects {
            UpdateWorldPosition(enemy);
            self.ProcessDeath(enemy);
        } else {
            self.enemyManager.activeEnemyCount += 1;
            let stopped = self.player.bombState.isInUse || self.player.playerState != PLAYER_STATE_ALIVE;
            if (enemy.pauseTimer && stopped) || enemy.forcePause {
                enemy.bossTimer.Decrement(1);
            } else {
                if !self.RunEnemyScripts(enemy) {
                    return false;
                }
                damageOccurred = self.UpdateEnemyContact(enemy);

                if enemy.deathLatch && enemy.life > 0 {
                    enemy.deathLatch = false;
                }
                if enemy.life <= 0 && !enemy.deathLatch && !enemy.noDeath {
                    self.ProcessDeath(enemy);
                }
            }
        }

        if enemy.boss && enemy.bossSlot == 0 && enemy.maxLife > 0 && !self.gui.IsDialoguePresent() {
            self.gui.bossLifeBarTargetSize = enemy.life as f32 / enemy.maxLife as f32;
        }
        self.UpdateDamageFlash(enemy, damageOccurred);
        if !self.gameManager.scriptedUpdateFreeze {
            enemy.bossTimer.Tick();
        }
        if enemy.damageReductionTimer > 0 {
            enemy.damageReductionTimer -= 1;
        }
        true
    }

    fn RunEnemyScripts(&mut self, enemy: &mut Enemy) -> bool {
        if enemy.linkedChild {
            self.UpdateYoukaiAlignment(enemy);
        }

        // A phase callback restarts the ECL pass within the same frame.
        for _ in 0..8 {
            if !self.RunEcl(enemy) {
                enemy.active = false;
                self.Despawn(enemy);
                return false;
            }

            enemy.ClampPosition();
            enemy.IntegrateVelocity();
            enemy.ClampPosition();
            if enemy.inheritParentPosition {
                if let Some(Some(parent)) = enemy.parentEnemy.map(|i| self.enemyManager.enemies[i].as_ref()) {
                    enemy.positionOffset = parent.position;
                }
            }
            UpdateWorldPosition(enemy);

            if !self.UpdateBounds(enemy) {
                enemy.active = false;
                self.Despawn(enemy);
                return false;
            }
            if self.HandleLifeCallback(enemy) {
                continue;
            }
            if enemy.timerCallbackThresholdFrames >= 0 && self.HandleTimerCallback(enemy) {
                continue;
            }
            break;
        }

        enemy.vm.color1 = enemy.displayColor;
        self.ExecuteScript(&mut enemy.vm);
        enemy.displayColor = enemy.vm.color1;
        for vm in &mut enemy.secondaryVms {
            if vm.scriptIndex >= 0 && self.ExecuteScript(vm) {
                vm.scriptIndex = -1;
            }
        }
        true
    }

    /// False once an enemy that was on screen has left it.
    fn UpdateBounds(&mut self, enemy: &mut Enemy) -> bool {
        let size = enemy.vm.loadedSprite.and_then(|sprite| {
            self.anmFiles.get(enemy.vm.anmFileIndex).and_then(|anm| anm.sprites.get(sprite))
        });
        let Some(size) = size.map(|sprite| (sprite.widthPx, sprite.heightPx)) else {
            enemy.noSprite = true;
            return true;
        };
        let inside = self.gameManager.IsWithinPlayfield(enemy.worldPosition.x, enemy.worldPosition.y, size.0, size.1);
        if !enemy.noSprite && !enemy.hasBeenInBounds && inside {
            enemy.hasBeenInBounds = true;
        } else if enemy.hasBeenInBounds && !enemy.allowOffscreen && !inside {
            return false;
        }
        true
    }

    /// Body collision and player damage. Returns true if damage was dealt.
    fn UpdateEnemyContact(&mut self, enemy: &mut Enemy) -> bool {
        if enemy.noSprite || enemy.hidePrimaryAnm || enemy.youkaiAligned {
            return false;
        }
        if enemy.collision {
            // CheckPlayerCollision shrinks the box before the hurtbox test.
            let size: Float3 = enemy.hitboxDimensions * (2.0 / 3.0);
            self.CheckBulletCollision(&enemy.worldPosition, &size);
        }
        enemy.lastDamage = 0;
        if !enemy.acceptsDamage {
            return false;
        }

        let mut damageOccurred = false;
        let mut damage = self.CalcDamageToEnemy(
            enemy.worldPosition,
            enemy.hitboxDimensions,
            &mut enemy.playerShotHitAccumulator,
        );
        if enemy.secondaryHitboxDimensions.x > 0.0 {
            let extraDamage = self.CalcDamageToEnemy(
                enemy.worldPosition,
                enemy.secondaryHitboxDimensions,
                &mut enemy.playerShotHitAccumulator,
            );
            let divisor = if matches!(self.gameManager.shotType, 3 | 11) { 6.5 } else { 1.7 };
            damage = (damage as f32 + extraDamage as f32 / divisor) as i32;
        }

        if damage > 0 {
            damage = damage.min(70);
            self.gameManager.AddScore(10 * (damage / 5));
            if enemy.damageable {
                if self.spellcardActive {
                    damage = if damage > 7 { damage / 7 } else { damage.min(1) };
                }
                if enemy.damageReductionTimer > 0 {
                    damage = if enemy.boss { damage / 9 } else { 0 };
                }
                enemy.life -= damage;
                enemy.lastDamage = damage;
                self.ApplyDamageToParent(enemy, damage);
            }
            damageOccurred = true;
        }
        self.UpdateHomingTarget(enemy);
        damageOccurred
    }

    /// Remembers the enemies that homing shots and options follow.
    fn UpdateHomingTarget(&mut self, enemy: &Enemy) {
        let player = self.player.position;
        let position = enemy.worldPosition;
        if enemy.boss {
            let previous = (self.player.tailPosition0.x - player.x).abs();
            if !self.player.enemyTrackedPositionValid || previous > (position.x - player.x).abs() {
                self.player.tailPosition0 = position;
            }
            self.player.enemyTrackedPositionValid = true;
        }
        if !self.player.enemyTrackedPositionValid && self.player.tailPosition0.y < position.y {
            self.player.tailPosition0 = position;
        }
        if (position.x - player.x).abs() < 64.0 && enemy.parentEnemy.is_none() {
            let lower = match self.player.optionHomingTarget {
                None => true,
                Some(slot) => self
                    .enemyManager
                    .enemies
                    .get(slot)
                    .and_then(Option::as_ref)
                    .map_or(true, |other| other.position.y > position.y),
            };
            if lower {
                self.player.optionHomingTarget = Some(enemy.enemyIndex);
            }
        }
    }

    /// The `process_enemy_death:` block.
    fn ProcessDeath(&mut self, enemy: &mut Enemy) {
        enemy.deathLatch = true;
        enemy.timerCallbackThresholdFrames = -1;
        enemy.lifeCallbackThresholds = [-1; 4];
        enemy.ReleaseChildEclBlocks();
        if let Some(Some(parent)) = enemy.parentEnemy.map(|i| self.enemyManager.enemies[i].as_mut()) {
            parent.linkedChildCount -= 1;
        }
        self.DetachEnemyChain(enemy);

        match enemy.deathMode {
            // END_BOSS_PHASE
            3 => {
                enemy.life = 1;
                enemy.damageable = false;
                enemy.deathMode = 0;
                self.bossPresent = false;
                self.GrantInvulnerability(90);
                enemy.pauseTimer = false;
                enemy.noDamageDuringStop = false;
            }
            // DEACTIVATE, PERSIST_NONINTERACTIVE, KEEP_RUNTIME_STATE
            0..=2 => {
                if enemy.deathMode == 1 {
                    self.gameManager.AddScore(enemy.score);
                    enemy.persistAfterDeath = true;
                    enemy.collision = false;
                    enemy.damageable = false;
                    enemy.acceptsDamage = false;
                } else if enemy.deathMode == 0 {
                    self.gameManager.AddScore(enemy.score);
                    enemy.active = false;
                }
                if enemy.deathMode != 2 && enemy.boss {
                    self.bossPresent = false;
                }
                self.DropItems(enemy, false);
                if enemy.boss && !self.spellcardActive {
                    let bonus = self.DespawnBullets(8000);
                    self.gameManager.AddScore(bonus);
                    self.KillAllNonBossEnemies(None);
                }
                enemy.life = 0;
            }
            _ => {}
        }

        if !enemy.suppressDeathEffects
            && (self.gameManager.GaugeIsExtremelyHuman() || self.gameManager.GaugeIsExtremelyYoukai())
        {
            self.SpawnItem(enemy.worldPosition, ITEM_TIME, ITEM_STATE_AUTOCOLLECT);
        }

        if enemy.deathCallbackSubId >= 0 {
            enemy.ResetBulletRankInfluence();
            enemy.activeEclCallStackDepth = 0;
            enemy.mainEclCallStackDepth = 0;
            enemy.lifeCallbackThresholds = [-1; 4];
            enemy.timerCallbackThresholdFrames = -1;
            enemy.ReleaseChildEclBlocks();
            enemy.bulletSpawnDescriptor = self.enemyManager.spawnTemplate.bulletSpawnDescriptor;
            enemy.shootIntervalFrames = 0;
            self.eclManager.CallEclSub(&mut enemy.activeEclContext, enemy.deathCallbackSubId);
            enemy.deathCallbackSubId = -1;
        }
    }

    /// Draws the four groups in order. Trails are not drawn.
    pub fn EnemyManager_OnDraw(&self, list: &mut DrawList) {
        for group in 0..4u8 {
            for enemy in self.enemyManager.enemies.iter().flatten() {
                if enemy.drawGroup != group || enemy.noSprite {
                    continue;
                }
                let secondary = enemy.secondaryVms[0];
                if secondary.scriptIndex >= 0 {
                    let mut vm = secondary;
                    if vm.r#type != 0 {
                        vm.rotation.z = enemy.movementAngle;
                    }
                    let offset = if enemy.extraVmFixedOffset { enemy.vm.pos2 } else { vm.pos2 };
                    vm.pos = enemy.worldPosition + offset;
                    self.DrawVm(list, vm);
                }
                if !enemy.hidePrimaryAnm {
                    let mut vm = enemy.vm;
                    if enemy.rotateAnmWithMovement {
                        vm.rotation.z = enemy.movementAngle;
                    }
                    vm.pos = enemy.worldPosition + vm.pos2;
                    self.DrawVm(list, vm);
                }
            }
        }
    }

    fn UpdateDamageFlash(&mut self, enemy: &mut Enemy, damageOccurred: bool) {
        let alpha = enemy.vm.color1.Get(COLOR_A);
        if enemy.youkaiAligned {
            enemy.vm.color2.Set(COLOR_R, 0x20);
            enemy.vm.color2.Set(COLOR_G, 0x20);
            enemy.vm.color2.Set(COLOR_B, 0xc0);
            enemy.vm.color2.Set(COLOR_A, alpha / 2);
            enemy.vm.flag17 = true;
        } else if enemy.damageFlashTimer != 0 {
            enemy.damageFlashTimer -= 1;
            enemy.vm.flag17 = false;
        } else if damageOccurred {
            enemy.vm.color2.Set(COLOR_R, 0xff);
            enemy.vm.color2.Set(COLOR_G, 0x60);
            enemy.vm.color2.Set(COLOR_B, 0x80);
            enemy.vm.color2.Set(COLOR_A, alpha);
            enemy.vm.flag17 = true;
            enemy.damageFlashTimer = 1;
        } else {
            enemy.vm.flag17 = false;
        }
    }
}
