//! Items (ItemManager.cpp). The linked list is a Vec of slot numbers in
//! insertion order. Score popups and sounds are not ported.

use crate::th08::{DrawList, Globals, SetAndExecuteScriptIdx, ANM_FILE_SLOT_BULLET_AND_EFFECT};
use crate::AnmManager::AnmVm;
use crate::Float3::Float3;
use crate::GameManager::MAX_POWER;
use crate::Player::{PLAYER_STATE_DYING, PLAYER_STATE_SPAWNING};
use crate::Supervisor::ZunTimer;
use crate::ZunColor::COLOR_WHITE;

pub const ITEM_POWER_SMALL: i32 = 0;
pub const ITEM_POINT: i32 = 1;
pub const ITEM_POWER_BIG: i32 = 2;
pub const ITEM_BOMB: i32 = 3;
pub const ITEM_POWER_FULL: i32 = 4;
pub const ITEM_EXTEND: i32 = 5;
pub const ITEM_POINT_STAR: i32 = 6;
pub const ITEM_TIME: i32 = 7;
pub const ITEM_POINT_SMALL: i32 = 8;
pub const ITEM_TIME_APEX_AUTOCOLLECT_REQUEST: i32 = 10;

pub const ITEM_STATE_DEFAULT: i32 = 0;
pub const ITEM_STATE_AUTOCOLLECT: i32 = 1;
pub const ITEM_STATE_DEATH_DROP_SPREAD: i32 = 2;
pub const ITEM_STATE_TIME_RISING: i32 = 3;
pub const ITEM_STATE_TIME_RISING_TO_APEX: i32 = 5;

pub const MAX_ITEMS: usize = 2096;

#[derive(Clone, Copy, Default)]
pub struct Item {
    pub sprite: AnmVm,
    pub currentPosition: Float3,
    pub startPositionOrVelocity: Float3,
    pub targetPosition: Float3,
    pub timer: ZunTimer,
    pub itemType: i32,
    pub isInUse: bool,
    pub isOnscreen: bool,
    pub state: i32,
    pub isMaxValue: bool,
}

#[derive(Default)]
pub struct ItemManager {
    pub items: Vec<Item>,
    pub itemList: Vec<usize>,
    pub nextIndex: usize,
}

impl ItemManager {
    pub fn Initialize(&mut self) {
        self.items = vec![Item::default(); MAX_ITEMS];
        self.itemList.clear();
        self.nextIndex = 0;
    }

    pub fn CancelAutoCollect(&mut self) {
        for &slot in &self.itemList {
            let item = &mut self.items[slot];
            if item.state == ITEM_STATE_AUTOCOLLECT {
                item.state = ITEM_STATE_DEFAULT;
                item.startPositionOrVelocity = Float3::new(0.0, -0.9, 0.0);
            }
        }
    }
}

impl Globals {
    pub fn SpawnItem(&mut self, position: Float3, itemType: i32, state: i32) {
        if position.x < -64.0 || position.x > 448.0 || self.itemManager.items.is_empty() {
            return;
        }
        let mut itemType = itemType;
        let mut state = state;
        if self.gameManager.power >= MAX_POWER && (itemType == ITEM_POWER_SMALL || itemType == ITEM_POWER_BIG) {
            itemType = ITEM_POINT_SMALL;
        }
        if itemType == ITEM_TIME {
            state = ITEM_STATE_TIME_RISING;
        } else if itemType == ITEM_TIME_APEX_AUTOCOLLECT_REQUEST {
            state = ITEM_STATE_TIME_RISING_TO_APEX;
            itemType = ITEM_TIME;
        }

        let mut free = None;
        for k in 0..MAX_ITEMS {
            let slot = (self.itemManager.nextIndex + k) % MAX_ITEMS;
            if !self.itemManager.items[slot].isInUse {
                free = Some(slot);
                break;
            }
            // Time orbs are dropped instead of searching further.
            if itemType == ITEM_TIME {
                return;
            }
        }
        let Some(slot) = free else {
            return;
        };
        self.itemManager.nextIndex = (slot + 1) % MAX_ITEMS;

        let mut item = Item {
            isInUse: true,
            currentPosition: position,
            startPositionOrVelocity: Float3::new(0.0, -2.2, 0.0),
            itemType,
            state,
            isOnscreen: true,
            ..Item::default()
        };
        item.timer.SetCurrent(0);
        let dying = self.player.playerState == PLAYER_STATE_DYING;
        let rng = &mut self.anmManager.rng;
        if state == ITEM_STATE_DEATH_DROP_SPREAD {
            item.targetPosition.x = rng.GetRandomF32InRange(288.0) + 48.0;
            item.targetPosition.y = rng.GetRandomF32InRange(192.0) - 64.0;
            item.startPositionOrVelocity = item.currentPosition;
        } else if state == ITEM_STATE_TIME_RISING || state == ITEM_STATE_TIME_RISING_TO_APEX {
            item.startPositionOrVelocity.y = -2.0 - rng.GetRandomF32InRange(0.2);
            item.startPositionOrVelocity.x = rng.GetRandomF32SignedInRange(0.6);
            if dying {
                item.state = ITEM_STATE_DEFAULT;
                item.startPositionOrVelocity = Float3::new(0.0, -0.9, 0.0);
            }
        }
        SetAndExecuteScriptIdx(
            &mut self.anmManager,
            &mut self.anmFiles,
            ANM_FILE_SLOT_BULLET_AND_EFFECT,
            &mut item.sprite,
            itemType + 61,
        );
        item.sprite.color1.d3dColor = COLOR_WHITE;
        item.sprite.zWriteDisabled = true;
        self.itemManager.items[slot] = item;
        self.itemManager.itemList.push(slot);
    }

    pub fn ItemManager_OnUpdate(&mut self) {
        let mut position = 0;
        // Items spawned while collecting are appended and visited this frame.
        while position < self.itemManager.itemList.len() {
            let slot = self.itemManager.itemList[position];
            let mut item = self.itemManager.items[slot];
            if self.UpdateItem(&mut item) {
                // Keep changes other code made to the type while collecting.
                self.itemManager.items[slot].isInUse = false;
                self.itemManager.itemList.remove(position);
            } else {
                self.itemManager.items[slot] = item;
                position += 1;
            }
        }
        if self.player.timeOrbGaugeChangeSuppressionTimer > 0 {
            self.player.timeOrbGaugeChangeSuppressionTimer -= 1;
        }
    }

    /// Returns true when the item is gone.
    fn UpdateItem(&mut self, item: &mut Item) -> bool {
        let sht = if self.player.focusMode != 0 {
            &self.player.secondaryShtFile
        } else {
            &self.player.primaryShtFile
        };
        let speed = sht.itemMovementSpeed;
        let autoCollectSpeed = self.player.primaryShtFile.itemAutoCollectSpeed;
        let valueLine = self.player.primaryShtFile.pointItemValueLine;
        let dying = self.player.playerState == PLAYER_STATE_DYING;
        let fallSlowly = Float3::new(0.0, -0.7, 0.0);

        let mut moveItem = true;
        let mut executeOnly = false;
        match item.state {
            ITEM_STATE_DEATH_DROP_SPREAD => {
                if item.timer.current < 60 {
                    let interp = item.timer.current as f32 / 60.0;
                    item.currentPosition =
                        item.targetPosition * interp + item.startPositionOrVelocity * (1.0 - interp);
                    moveItem = false;
                } else if item.timer.current == 60 {
                    item.startPositionOrVelocity = Float3::default();
                    item.state = ITEM_STATE_DEFAULT;
                }
            }
            ITEM_STATE_TIME_RISING => {
                item.startPositionOrVelocity.y += 0.05;
                if item.startPositionOrVelocity.y > 0.0 || self.player.shotTimer.current < 0 {
                    item.state = ITEM_STATE_AUTOCOLLECT;
                }
                if dying {
                    item.state = ITEM_STATE_DEFAULT;
                    item.startPositionOrVelocity = fallSlowly;
                }
            }
            ITEM_STATE_TIME_RISING_TO_APEX => {
                item.startPositionOrVelocity.y += 0.05;
                item.currentPosition += item.startPositionOrVelocity * speed;
                if item.startPositionOrVelocity.y > 0.0 {
                    item.state = ITEM_STATE_AUTOCOLLECT;
                    if dying {
                        item.state = ITEM_STATE_DEFAULT;
                        item.startPositionOrVelocity = fallSlowly;
                    }
                } else {
                    moveItem = false;
                    executeOnly = true;
                }
            }
            _ => {
                let lineCollect = self.player.position.y < valueLine
                    && (self.gameManager.power >= MAX_POWER
                        || self.player.focusMode != 0
                        || self.gameManager.shotType == 1
                        || self.gameManager.shotType == 6);
                if item.state == ITEM_STATE_AUTOCOLLECT || lineCollect {
                    if !dying && self.player.playerState != PLAYER_STATE_SPAWNING {
                        let angle = self.player.AngleToPoint(&item.currentPosition);
                        item.startPositionOrVelocity.FromAngleMagnitude(angle, autoCollectSpeed);
                        item.state = ITEM_STATE_AUTOCOLLECT;
                        item.currentPosition += item.startPositionOrVelocity;
                        moveItem = false;
                    } else {
                        item.startPositionOrVelocity.y = -0.7;
                        item.state = ITEM_STATE_DEFAULT;
                    }
                } else {
                    item.startPositionOrVelocity.x = 0.0;
                    item.startPositionOrVelocity.z = 0.0;
                    if item.startPositionOrVelocity.y < -2.2 {
                        item.startPositionOrVelocity.y = -2.2;
                    }
                }
            }
        }

        if moveItem {
            item.currentPosition += item.startPositionOrVelocity * speed;
            if item.state == ITEM_STATE_DEFAULT && 448.0 + 16.0 <= item.currentPosition.y {
                self.gameManager.DecreaseSubrank(3);
                return true;
            }
            if item.startPositionOrVelocity.y < 3.0 {
                item.startPositionOrVelocity.y += 0.03 * speed;
            } else {
                item.startPositionOrVelocity.y = 3.0;
            }
        }

        if !executeOnly && item.state != ITEM_STATE_TIME_RISING {
            let size = self.player.primaryShtFile.itemCollectionBoxSize;
            if self.player.CalcItemBoxCollision(&item.currentPosition, &Float3::new(size, size, 16.0)) {
                self.CollectItem(item);
                return true;
            }
        }

        item.timer.Tick();
        if item.sprite.currentInstruction.is_some() {
            self.ExecuteScript(&mut item.sprite);
        }
        false
    }

    fn CollectItem(&mut self, item: &mut Item) {
        match item.itemType {
            ITEM_POWER_SMALL => self.CollectPower(1, true),
            ITEM_POWER_BIG => self.CollectPower(8, false),
            ITEM_POINT => self.CollectPoint(item),
            ITEM_POINT_SMALL => self.CollectPointSmall(item),
            ITEM_BOMB => {
                if self.gameManager.bombsRemaining < 8 {
                    self.gameManager.bombsRemaining += 1;
                }
                self.gameManager.IncreaseSubrank(5);
            }
            ITEM_EXTEND => self.gameManager.CollectExtend(),
            ITEM_POWER_FULL => {
                if self.gameManager.power < MAX_POWER {
                    self.RemoveAllBullets(1);
                    self.ConvertAllPowerItemsToTimeOrbs();
                }
                self.gameManager.SetPower(MAX_POWER);
                self.gameManager.AddScore(1000);
            }
            ITEM_POINT_STAR => {
                let score = if self.player.itemTimeOrbMode == 0 {
                    ((self.gameManager.graze / 40) * 10 + 300).max(10)
                } else {
                    100
                };
                self.gameManager.AddScore(score);
            }
            ITEM_TIME => self.CollectTimeOrb(),
            _ => {}
        }
    }

    /// CollectPowerSmall and CollectPowerBig.
    fn CollectPower(&mut self, amount: i32, small: bool) {
        if self.gameManager.power < MAX_POWER {
            self.gameManager.AddPower(amount);
            if self.gameManager.power >= MAX_POWER {
                if !self.spellcardActive {
                    self.RemoveAllBullets(1);
                }
                self.ConvertAllPowerItemsToTimeOrbs();
            }
            self.gameManager.AddScore(10);
        }
        if small {
            self.gameManager.IncreaseSubrank(1);
        }
    }

    fn PointItemValue(&self, item: &Item) -> i32 {
        let base = self.gameManager.pointItemValue;
        let line = self.player.primaryShtFile.pointItemValueLine;
        if item.isMaxValue || item.currentPosition.y < line {
            base
        } else {
            base / 2 - (item.currentPosition.y - line) as i32 * (base / 1000)
        }
    }

    fn CollectPoint(&mut self, item: &mut Item) {
        let base = self.gameManager.pointItemValue;
        let mut value = self.PointItemValue(item);
        value -= value % 10;
        if self.gameManager.GaugeIsExtremelyHuman() {
            value += value;
        }
        self.gameManager.AddScore(value);
        self.gameManager.pointItemsCollectedInStage += 1;
        self.gameManager.pointItemsCollected += 1;
        self.gameManager.IncreaseSubrank(if value >= base { 10 } else { 3 });
        for _ in 0..8 {
            self.gameManager.UpdatePointItemExtendThreshold();
            if self.gameManager.pointItemsCollected < self.gameManager.nextPointItemExtendThreshold {
                break;
            }
            self.gameManager.CollectExtend();
            self.gameManager.pointItemExtendsSoFar += 1;
        }
    }

    fn CollectPointSmall(&mut self, item: &mut Item) {
        let mut value = self.PointItemValue(item) / 10;
        value -= value % 10;
        if self.gameManager.GaugeIsExtremelyHuman() {
            value += value;
        }
        self.gameManager.AddScore(value);
    }

    fn CollectTimeOrb(&mut self) {
        let score = if self.player.itemTimeOrbMode != 0 {
            100
        } else if self.gameManager.pointItemsCollectedInStage >= 2000 {
            10000
        } else {
            ((self.gameManager.pointItemsCollected / 2) * 10).max(100)
        };
        self.gameManager.AddScore(score);
        self.gameManager.AddTimeOrbs(1);
        if self.player.timeOrbGaugeChangeSuppressionTimer == 0 {
            let amount = if self.player.focusMode != 0 { 111 } else { -111 };
            self.AddToYoukaiGauge(amount, false);
        }
    }

    pub fn AutoCollectAllItems(&mut self) {
        for &slot in &self.itemManager.itemList {
            let item = &mut self.itemManager.items[slot];
            item.state = ITEM_STATE_AUTOCOLLECT;
            item.startPositionOrVelocity = Float3::new(0.0, -0.5, 0.0);
        }
    }

    pub fn ConvertAllPowerItemsToTimeOrbs(&mut self) {
        for index in 0..self.itemManager.itemList.len() {
            let slot = self.itemManager.itemList[index];
            let item = &mut self.itemManager.items[slot];
            if item.itemType != ITEM_POWER_SMALL && item.itemType != ITEM_POWER_BIG {
                continue;
            }
            if item.startPositionOrVelocity.y > -0.5 {
                item.startPositionOrVelocity = Float3::new(0.0, -0.5, 0.0);
            }
            item.itemType = ITEM_POINT_SMALL;
            SetAndExecuteScriptIdx(
                &mut self.anmManager,
                &mut self.anmFiles,
                ANM_FILE_SLOT_BULLET_AND_EFFECT,
                &mut item.sprite,
                ITEM_POINT_SMALL + 61,
            );
        }
    }

    pub fn ItemManager_OnDraw(&mut self, list: &mut DrawList) {
        for index in 0..self.itemManager.itemList.len() {
            let slot = self.itemManager.itemList[index];
            let mut item = self.itemManager.items[slot];
            let y = item.currentPosition.y;
            item.sprite.pos = Float3::new(item.currentPosition.x, y, 0.15);
            let anm = &self.anmFiles[ANM_FILE_SLOT_BULLET_AND_EFFECT];
            if y < -8.0 {
                // Above the screen: show the arrow sprite at the top edge.
                item.sprite.pos.y = 8.0;
                if item.isOnscreen {
                    anm.SetSprite(&mut item.sprite, item.itemType + 0xb6);
                    item.isOnscreen = false;
                }
                let alpha = (255 - (((8.0 - y) * 255.0) / 128.0) as i32).max(0x40) as u32;
                item.sprite.color1.d3dColor = (item.sprite.color1.d3dColor & 0xffffff) | (alpha << 24);
            } else if !item.isOnscreen {
                anm.SetSprite(&mut item.sprite, item.itemType + 0xac);
                item.isOnscreen = true;
                item.sprite.color1.d3dColor = COLOR_WHITE;
            }
            self.DrawVm(list, item.sprite);
            self.itemManager.items[slot] = item;
        }
    }
}
