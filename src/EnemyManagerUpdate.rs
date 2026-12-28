//! EnemyManager::OnUpdate (EnemyManagerUpdate.cpp). Player collision and damage
//! use the stand-in in Player.rs.

use crate::th08::{DrawList, Globals};
use crate::EnemyManager::{Enemy, MAX_ENEMIES};
use crate::Float3::Float3;
use crate::Player::SHOT_DAMAGE;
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
            if enemy.forcePause {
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

        self.UpdateDamageFlash(enemy, damageOccurred);
        enemy.bossTimer.Tick();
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

    /// Body collision and the test shot. Returns true if damage was dealt.
    fn UpdateEnemyContact(&mut self, enemy: &mut Enemy) -> bool {
        if enemy.noSprite || enemy.hidePrimaryAnm || enemy.youkaiAligned {
            return false;
        }
        if enemy.collision {
            let size: Float3 = enemy.hitboxDimensions * (2.0 / 3.0);
            self.player.CheckBulletCollision(&enemy.worldPosition, &size);
        }
        enemy.lastDamage = 0;
        if !enemy.acceptsDamage || !self.player.shooting {
            return false;
        }
        let dx = (self.player.position.x - enemy.worldPosition.x).abs();
        let y = enemy.worldPosition.y;
        if dx > enemy.hitboxDimensions.x / 2.0 + 8.0 || y >= self.player.position.y || y < -16.0 {
            return false;
        }

        let mut damage = SHOT_DAMAGE;
        if enemy.damageable {
            if self.spellcardActive && damage > 7 {
                damage /= 7;
            }
            if enemy.damageReductionTimer > 0 {
                damage = if enemy.boss { damage / 9 } else { 0 };
            }
            enemy.life -= damage;
            enemy.lastDamage = damage;
            self.ApplyDamageToParent(enemy, damage);
            self.gameManager.AddScore(10 * (damage / 5));
        }
        true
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
                self.player.invulnerable = self.player.invulnerable.max(90);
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
                if enemy.boss && !self.spellcardActive {
                    self.DespawnBullets(8000);
                    self.KillAllNonBossEnemies(None);
                }
                enemy.life = 0;
            }
            _ => {}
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
