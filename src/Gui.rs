//! Dialogue, boss bar, side panel and stage results (Gui.cpp).
//!
//! All dialogue and spell card names are read from the user's th08.dat at run
//! time. Text is handed to the browser as Shift-JIS bytes. Not ported: music,
//! the clock of the night, endings, enemy name graphics and the arcade blur.

use crate::th08::{Globals, SetAndExecuteScriptIdx, DrawList, ARCADE_LEFT, ARCADE_TOP, TEXTURE_NONE};
use crate::th08::{ANM_FILE_SLOT_FACE_ENEMY_PRIMARY, ANM_FILE_SLOT_FACE_PLAYER_PRIMARY};
use crate::AnmManager::AnmVm;
use crate::Player::{PLAYER_STATE_DYING, TH_BUTTON_DOWN, TH_BUTTON_SHOOT, TH_BUTTON_SKIP, TH_BUTTON_UP};

pub const GUI_MSG_DELETE: u8 = 0;
pub const GUI_MSG_SET_PORTRAIT_ANM_SCRIPT: u8 = 1;
pub const GUI_MSG_SET_PORTRAIT_SPRITE: u8 = 2;
pub const GUI_MSG_SHOW_DIALOGUE_TEXT: u8 = 3;
pub const GUI_MSG_WAIT: u8 = 4;
pub const GUI_MSG_INTERRUPT_PORTRAIT_ANM: u8 = 5;
pub const GUI_MSG_RESUME_ECL: u8 = 6;
pub const GUI_MSG_SHOW_INTRO_TEXT: u8 = 8;
pub const GUI_MSG_SHOW_STAGE_RESULTS: u8 = 9;
pub const GUI_MSG_HALT: u8 = 10;
pub const GUI_MSG_END_STAGE: u8 = 11;
pub const GUI_MSG_SET_DIALOGUE_SKIPPABLE: u8 = 13;
pub const GUI_MSG_FADE_SCREEN: u8 = 14;
pub const GUI_MSG_CONFIGURE_ALL_PORTRAITS: u8 = 15;
pub const GUI_MSG_SHOW_SPEAKER_TEXT: u8 = 16;
pub const GUI_MSG_CONFIGURE_PORTRAIT: u8 = 17;
pub const GUI_MSG_SET_TEXT_BOX_VISIBLE: u8 = 18;
pub const GUI_MSG_SHOW_TOP_TEXT: u8 = 19;
pub const GUI_MSG_SHOW_BOTTOM_TEXT: u8 = 20;
pub const GUI_MSG_SHOW_SELECTION: u8 = 21;
pub const GUI_MSG_READ_SELECTED_MESSAGE: u8 = 22;

pub const g_GuiStageClearBonuses: [i32; 9] =
    [1000000, 1500000, 2000000, 2500000, 2500000, 3000000, 4000000, 6000000, 6660000];
const g_GuiMessageTextColors: [u32; 4] = [0x00e8f0ff, 0x00f0e8ff, 0x00ffe8f0, 0x00ffe8f0];

/// Message file suffixes per stage, for the four teams' groups of shot types.
const g_GuiMessageFiles: [[&str; 12]; 9] = [
    ["1a", "1b", "1c", "1d", "1a", "1a", "1b", "1b", "1c", "1c", "1d", "1d"],
    ["2a", "2b", "2c", "2d", "2a", "2a", "2b", "2b", "2c", "2c", "2d", "2d"],
    ["3a", "3b", "3c", "3d", "3a", "3a", "3b", "3b", "3c", "3c", "3d", "3d"],
    ["4dm", "4ab", "4ac", "4dm", "4dm", "4dm", "4ab", "4ab", "4ac", "4ac", "4dm", "4dm"],
    ["4ba", "4dm", "4dm", "4bd", "4ba", "4ba", "4dm", "4dm", "4dm", "4dm", "4bd", "4bd"],
    ["5a", "5b", "5c", "5d", "5a", "5a", "5b", "5b", "5c", "5c", "5d", "5d"],
    ["6a", "6b", "6c", "6d", "6a", "6a", "6b", "6b", "6c", "6c", "6d", "6d"],
    ["7a", "7b", "7c", "7d", "7a", "7a", "7b", "7b", "7c", "7c", "7d", "7d"],
    ["8a", "8b", "8c", "8d", "8a", "8a", "8b", "8b", "8c", "8c", "8d", "8d"],
];

pub fn MessageFileName(stage: usize, shotType: i32) -> String {
    let suffix = g_GuiMessageFiles[stage.min(8)][shotType.clamp(0, 11) as usize];
    format!("msg{suffix}.dat")
}

#[derive(Default)]
pub struct GuiMsgVm {
    /// The whole message file of the stage.
    pub msgFile: Vec<u8>,
    pub currentInstr: usize,
    pub currentMsgIdx: i32,
    pub portraits: [AnmVm; 4],
    pub introLines: [AnmVm; 2],
    pub dialogueLines: [Vec<u8>; 2],
    pub lineColors: [u32; 2],
    pub timer: i32,
    pub framesElapsedDuringPause: i32,
    pub waitThreshold: i32,
    pub textColorIndex: usize,
    pub resetDialogueLines: bool,
    pub dialogueLineIndex: usize,
    pub currentPortraitIndex: i32,
    pub dialogueSkippable: bool,
    pub textBoxVisible: bool,
    pub ignoreWaitCounter: i32,
    pub selectedOption: i32,
    pub selecting: bool,
}

#[derive(Default)]
pub struct GuiStageClearState {
    pub graze: i32,
    pub pointItemsCollected: i32,
    pub timeOrbs: i32,
    pub stageBonus: i32,
    pub total: i64,
}

#[derive(Default)]
pub struct Gui {
    pub message: GuiMsgVm,
    pub bossLifeBarTargetSize: f32,
    pub bossLifeBarDisplayedSize: f32,
    pub spellName: Vec<u8>,
    pub stageClear: GuiStageClearState,
    pub stageClearScreenState: u8,
    pub stageClearTimer: i32,
    pub endTimer: i32,
    /// Frames since the screen started to fade to white; 0 is no fade.
    pub fadeTimer: i32,
}

/// One line of text for the browser to draw on the 640x480 screen.
pub struct TextLine {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: u32,
    /// 0 left, 1 right, 2 centered.
    pub align: u32,
    pub text: Vec<u8>,
}

impl Gui {
    pub fn Initialize(&mut self) {
        *self = Gui::default();
        self.message.currentMsgIdx = -1;
    }

    /// The timeline waits while this is true.
    pub fn MsgWait(&self) -> bool {
        self.message.ignoreWaitCounter <= 0 && self.message.currentMsgIdx >= 0
    }

    pub fn IsDialoguePresent(&self) -> bool {
        self.message.currentMsgIdx >= 0
    }

    pub fn LoadMsg(&mut self, data: Vec<u8>) {
        self.message.msgFile = data;
        self.message.currentMsgIdx = -1;
    }

    fn Read16(&self, offset: usize) -> i16 {
        match self.message.msgFile.get(offset..offset.saturating_add(2)) {
            Some(b) => i16::from_le_bytes([b[0], b[1]]),
            None => 0,
        }
    }

    fn Read32(&self, offset: usize) -> i32 {
        match self.message.msgFile.get(offset..offset.saturating_add(4)) {
            Some(b) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            None => 0,
        }
    }

    fn Read8(&self, offset: usize) -> u8 {
        self.message.msgFile.get(offset).copied().unwrap_or(0)
    }

    /// DecryptGuiMessageText.
    fn DecryptText(&self, offset: usize) -> Vec<u8> {
        self.message
            .msgFile
            .iter()
            .skip(offset)
            .take(256)
            .map(|byte| byte ^ 0x77)
            .take_while(|&byte| byte != 0)
            .collect()
    }
}

/// The four portraits: player, partner, enemy, second enemy.
fn PortraitSlot(index: i32) -> Option<usize> {
    usize::try_from(index).ok().filter(|&i| i < 4)
}

impl Globals {
    pub fn MsgRead(&mut self, messageIndex: i32) {
        self.StartMessage(messageIndex);
    }

    fn StartMessage(&mut self, messageIndex: i32) {
        let mut messageIndex = messageIndex;
        let stage = self.currentStage;
        let msgFile = std::mem::take(&mut self.gui.message.msgFile);
        self.gui.message = GuiMsgVm { msgFile, ..GuiMsgVm::default() };
        self.gui.message.currentMsgIdx = -1;

        if messageIndex == 0 && (stage == 7 || stage == 8) {
            if self.anmFiles.len() > ANM_FILE_SLOT_FACE_ENEMY_PRIMARY + 1 {
                self.anmFiles.swap(ANM_FILE_SLOT_FACE_ENEMY_PRIMARY, ANM_FILE_SLOT_FACE_ENEMY_PRIMARY + 1);
            }
        } else if messageIndex == 10 && stage == 5 {
            // Clear records are not kept, so teams count as not having cleared
            // anything yet; solo characters always get the second route.
            let (index, option) = if self.gameManager.shotType > 3 { (3, 1) } else { (1, 0) };
            messageIndex = index;
            self.gui.message.selectedOption = option;
            self.gameManager.finalStageRoute = option;
        }

        let count = self.gui.Read32(0);
        if messageIndex < 0 || messageIndex >= count {
            return;
        }
        let offset = self.gui.Read32(4 + messageIndex as usize * 4) as usize;
        if offset >= self.gui.message.msgFile.len() {
            return;
        }
        let message = &mut self.gui.message;
        message.currentMsgIdx = messageIndex;
        message.currentInstr = offset;
        message.textBoxVisible = true;
        message.dialogueSkippable = true;
        message.waitThreshold = 6;
        message.resetDialogueLines = true;
        message.currentPortraitIndex = 0xff;

        self.RemoveAllBullets(1);
        self.KillAllNonBossEnemies(None);
        self.AutoCollectAllItems();
    }

    fn SetPortraitSprite(&mut self, slot: usize, spriteIdx: i32) {
        let file = ANM_FILE_SLOT_FACE_PLAYER_PRIMARY + slot;
        let vm = &mut self.gui.message.portraits[slot];
        vm.anmFileIndex = file;
        if let Some(anm) = self.anmFiles.get(file) {
            anm.SetSprite(vm, spriteIdx);
        }
    }

    /// The portrait part of the CONFIGURE_* instructions.
    fn FocusPortrait(&mut self, index: i32) {
        let message = &mut self.gui.message;
        if message.currentPortraitIndex != index {
            for j in 0..4 {
                let other = message.currentPortraitIndex == j && message.currentPortraitIndex / 2 != index / 2;
                message.portraits[j as usize].pendingInterrupt = if other { 6 } else { 4 };
            }
        }
        if let Some(slot) = PortraitSlot(index) {
            message.portraits[slot].pendingInterrupt = 3;
            message.textColorIndex = slot;
        }
        message.currentPortraitIndex = index;
        message.resetDialogueLines = true;
    }

    fn ShowLine(&mut self, line: usize, text: Vec<u8>, color: u32) {
        let message = &mut self.gui.message;
        let line = line.min(1);
        message.dialogueLines[line] = text;
        message.lineColors[line] = color & 0xffffff;
        message.framesElapsedDuringPause = 0;
    }

    fn Pressed(&self, button: u32) -> bool {
        self.player.input & button != 0 && self.player.previousInput & button == 0
    }

    pub fn RunMsg(&mut self) {
        if self.gui.message.currentMsgIdx < 0 {
            return;
        }
        if self.gui.message.ignoreWaitCounter > 0 {
            self.gui.message.ignoreWaitCounter -= 1;
        }
        let skipping = self.player.input & TH_BUTTON_SKIP != 0;
        if self.gui.message.dialogueSkippable && skipping {
            self.gui.message.timer = i32::from(self.gui.Read16(self.gui.message.currentInstr) as u16);
        }
        if self.player.playerState != PLAYER_STATE_DYING {
            self.AutoCollectAllItems();
        }

        // True for the `goto run_scripts` paths, which keep the timer still.
        let mut halted = false;
        for _ in 0..1000 {
            let instr = self.gui.message.currentInstr;
            if instr + 4 > self.gui.message.msgFile.len() {
                self.gui.message.currentMsgIdx = -1;
                return;
            }
            if self.gui.message.timer < i32::from(self.gui.Read16(instr) as u16) {
                break;
            }
            let opcode = self.gui.Read8(instr + 2);
            let size = usize::from(self.gui.Read8(instr + 3));
            let args = instr + 4;
            match opcode {
                GUI_MSG_DELETE => {
                    self.gui.message.currentMsgIdx = -1;
                    return;
                }
                GUI_MSG_CONFIGURE_ALL_PORTRAITS => {
                    let index = self.gui.Read32(args);
                    self.FocusPortrait(index);
                    for slot in 0..4 {
                        let sprite = self.gui.Read32(args + 4 + slot * 4);
                        if sprite >= 0 {
                            self.SetPortraitSprite(slot, sprite);
                        }
                    }
                }
                GUI_MSG_CONFIGURE_PORTRAIT => {
                    let index = self.gui.Read32(args);
                    let sprite = self.gui.Read32(args + 4);
                    self.FocusPortrait(index);
                    if let Some(slot) = PortraitSlot(index) {
                        if sprite >= 0 {
                            self.SetPortraitSprite(slot, sprite);
                        }
                    }
                }
                GUI_MSG_SET_PORTRAIT_ANM_SCRIPT => {
                    let index = i32::from(self.gui.Read16(args));
                    let script = i32::from(self.gui.Read16(args + 2));
                    if let Some(slot) = PortraitSlot(index) {
                        let vm = &mut self.gui.message.portraits[slot];
                        SetAndExecuteScriptIdx(
                            &mut self.anmManager,
                            &mut self.anmFiles,
                            ANM_FILE_SLOT_FACE_PLAYER_PRIMARY + slot,
                            vm,
                            script,
                        );
                        vm.pos2.x = if vm.spriteSize.x > 128.0 { -112.0 } else { 0.0 };
                    }
                }
                GUI_MSG_SET_PORTRAIT_SPRITE => {
                    let index = i32::from(self.gui.Read16(args));
                    let sprite = i32::from(self.gui.Read16(args + 2));
                    if let Some(slot) = PortraitSlot(index) {
                        self.SetPortraitSprite(slot, sprite);
                        let vm = &mut self.gui.message.portraits[slot];
                        if vm.spriteSize.x > 256.0 {
                            vm.pos2.x = -208.0;
                            vm.pos2.y = -50.0;
                        } else if vm.spriteSize.x > 128.0 {
                            vm.pos2.x = -80.0;
                        } else {
                            vm.pos2.x = 0.0;
                        }
                    }
                }
                GUI_MSG_SHOW_DIALOGUE_TEXT => {
                    let color = usize::try_from(self.gui.Read16(args)).unwrap_or(0);
                    let line = usize::try_from(self.gui.Read16(args + 2)).unwrap_or(0);
                    if line == 0 {
                        self.gui.message.dialogueLines[1].clear();
                    }
                    let text = self.gui.DecryptText(args + 4);
                    self.ShowLine(line, text, g_GuiMessageTextColors[color.min(3)]);
                }
                GUI_MSG_SHOW_SPEAKER_TEXT => {
                    if self.gui.message.resetDialogueLines {
                        self.gui.message.dialogueLines[1].clear();
                        self.gui.message.dialogueLineIndex = 0;
                    }
                    let text = self.gui.DecryptText(args);
                    let line = self.gui.message.dialogueLineIndex;
                    let color = g_GuiMessageTextColors[self.gui.message.textColorIndex.min(3)];
                    self.ShowLine(line, text, color);
                    self.gui.message.resetDialogueLines = false;
                    self.gui.message.dialogueLineIndex += 1;
                }
                GUI_MSG_SHOW_TOP_TEXT | GUI_MSG_SHOW_BOTTOM_TEXT => {
                    let text = self.gui.DecryptText(args);
                    let line = usize::from(opcode == GUI_MSG_SHOW_BOTTOM_TEXT);
                    self.ShowLine(line, text, g_GuiMessageTextColors[0]);
                }
                GUI_MSG_SHOW_SELECTION => {
                    self.gui.message.selecting = true;
                    if self.Pressed(TH_BUTTON_UP) {
                        self.gui.message.selectedOption = 0;
                    }
                    if self.Pressed(TH_BUTTON_DOWN) {
                        self.gui.message.selectedOption = 1;
                    }
                    let confirmed = self.Pressed(TH_BUTTON_SHOOT) && self.gui.message.framesElapsedDuringPause >= 60;
                    if !confirmed {
                        if self.gui.message.framesElapsedDuringPause < self.gui.Read32(args) {
                            self.gui.message.framesElapsedDuringPause += 1;
                            halted = true;
                            break;
                        }
                        self.gui.message.resetDialogueLines = true;
                        self.gui.message.waitThreshold = 30;
                    }
                }
                GUI_MSG_READ_SELECTED_MESSAGE => {
                    let option = self.gui.message.selectedOption;
                    self.gameManager.finalStageRoute = option;
                    self.MsgRead(option + 1);
                    if self.gui.message.currentMsgIdx < 0 {
                        return;
                    }
                    continue;
                }
                GUI_MSG_WAIT => {
                    if !self.gui.message.dialogueSkippable || !skipping {
                        let pressed = self.Pressed(TH_BUTTON_SHOOT)
                            && self.gui.message.framesElapsedDuringPause >= self.gui.message.waitThreshold;
                        if pressed {
                            self.gui.message.resetDialogueLines = true;
                            self.gui.message.waitThreshold = 8;
                        } else if self.gui.message.framesElapsedDuringPause >= self.gui.Read32(args) {
                            self.gui.message.resetDialogueLines = true;
                            self.gui.message.waitThreshold = 30;
                        } else {
                            self.gui.message.framesElapsedDuringPause += 1;
                            halted = true;
                            break;
                        }
                    }
                }
                GUI_MSG_INTERRUPT_PORTRAIT_ANM => {
                    let index = i32::from(self.gui.Read16(args));
                    let interrupt = self.gui.Read8(args + 2);
                    if let Some(slot) = PortraitSlot(index) {
                        self.gui.message.portraits[slot].pendingInterrupt = i16::from(interrupt);
                    }
                }
                GUI_MSG_RESUME_ECL => self.gui.message.ignoreWaitCounter += 1,
                GUI_MSG_SHOW_INTRO_TEXT => {
                    SetAndExecuteScriptIdx(
                        &mut self.anmManager,
                        &mut self.anmFiles,
                        ANM_FILE_SLOT_FACE_ENEMY_PRIMARY,
                        &mut self.gui.message.introLines[0],
                        1,
                    );
                    self.gui.message.framesElapsedDuringPause = 0;
                }
                GUI_MSG_SHOW_STAGE_RESULTS => self.ShowStageResults(),
                GUI_MSG_HALT => {
                    halted = true;
                    break;
                }
                GUI_MSG_END_STAGE => {
                    // Stages 6A, 6B and Extra end the game here.
                    if self.currentStage >= 6 {
                        self.gui.endTimer += 1;
                        if self.gui.endTimer >= 240 {
                            self.gameCleared = true;
                        }
                    }
                    halted = true;
                    break;
                }
                GUI_MSG_SET_DIALOGUE_SKIPPABLE => self.gui.message.dialogueSkippable = self.gui.Read8(args) != 0,
                GUI_MSG_SET_TEXT_BOX_VISIBLE => self.gui.message.textBoxVisible = self.gui.Read8(args) != 0,
                GUI_MSG_FADE_SCREEN => self.gui.fadeTimer = 1,
                _ => {}
            }
            self.gui.message.selecting = false;
            self.gui.message.currentInstr = args + size;
        }

        if !halted {
            self.gui.message.timer += 1;
        }
        let mut portraits = self.gui.message.portraits;
        for vm in &mut portraits {
            self.ExecuteScript(vm);
        }
        self.gui.message.portraits = portraits;
        let mut introLines = self.gui.message.introLines;
        for vm in &mut introLines {
            self.ExecuteScript(vm);
        }
        self.gui.message.introLines = introLines;
        if self.gui.message.timer < 60 && self.gui.message.dialogueSkippable && skipping {
            self.gui.message.timer = 60;
        }
    }

    fn ShowStageResults(&mut self) {
        if self.gui.stageClearScreenState != 0 {
            return;
        }
        self.gui.stageClear = GuiStageClearState {
            graze: self.gameManager.grazeInStage,
            pointItemsCollected: self.gameManager.pointItemsCollectedInStage,
            timeOrbs: self.gameManager.currentTimeOrbs,
            stageBonus: g_GuiStageClearBonuses[self.currentStage.min(8)],
            total: 0,
        };
        self.gui.stageClearScreenState = 1;
        self.gui.stageClearTimer = 0;
    }

    /// The stage clear part of Gui::UpdateStageElements and the boss bar.
    pub fn UpdateStageElements(&mut self) {
        if self.bossPresent && !self.gui.IsDialoguePresent() {
            let target = self.gui.bossLifeBarTargetSize;
            let shown = self.gui.bossLifeBarDisplayedSize;
            self.gui.bossLifeBarDisplayedSize = if target > shown {
                (shown + 0.01).min(target)
            } else {
                (shown - 0.02).max(target)
            };
        } else if !self.bossPresent {
            self.gui.bossLifeBarDisplayedSize = 0.0;
        }
        if self.gui.fadeTimer > 0 {
            self.gui.fadeTimer = (self.gui.fadeTimer + 1).min(442);
        }

        if self.gui.stageClearScreenState == 1 {
            let results = &self.gui.stageClear;
            let mut score = i64::from(results.stageBonus)
                + i64::from(results.graze) * 50
                + i64::from(results.pointItemsCollected) * 5000
                + i64::from(results.timeOrbs) * 100;
            if self.currentStage >= 6 {
                score += 2500000 * i64::from(self.gameManager.livesRemaining);
                score += 500000 * i64::from(self.gameManager.bombsRemaining);
            }
            score = match self.gameManager.difficulty {
                0 => score / 2,
                2 => score * 12 / 10,
                3 => score * 15 / 10,
                4 => score * 2,
                _ => score,
            };
            self.gui.stageClear.total = score;
            self.gameManager.score += score;
            self.gui.stageClearScreenState = 2;
        } else if self.gui.stageClearScreenState == 2 {
            self.gui.stageClearTimer += 1;
            // The original waits for the clock animation instead.
            let timer = self.gui.stageClearTimer;
            if self.currentStage < 6 && (timer >= 360 || (timer >= 90 && self.Pressed(TH_BUTTON_SHOOT))) {
                self.stageFinished = true;
            }
        }
    }

    pub fn Gui_OnUpdate(&mut self) {
        self.RunMsg();
        self.UpdateStageElements();
    }

    fn DrawScreenVm(&self, list: &mut DrawList, mut vm: AnmVm) {
        // DrawVm adds the playfield offset; these VMs are already on screen.
        vm.pos.x += vm.pos2.x - ARCADE_LEFT;
        vm.pos.y += vm.pos2.y - ARCADE_TOP;
        self.DrawVm(list, vm);
    }

    fn DrawBar(list: &mut DrawList, x: f32, y: f32, width: f32, height: f32, color: [f32; 4]) {
        let pos = [[x, y], [x + width, y], [x, y + height], [x + width, y + height]];
        list.Push(TEXTURE_NONE, 0, pos, [[0.0; 2]; 4], color);
    }

    pub fn Gui_OnDraw(&self, list: &mut DrawList) {
        if self.bossPresent && !self.gui.IsDialoguePresent() {
            let size = self.gui.bossLifeBarDisplayedSize.clamp(0.0, 1.0);
            let width = 300.0 * size;
            Self::DrawBar(list, ARCADE_LEFT + 8.0, ARCADE_TOP + 6.0, width, 4.0, [1.0, 0.85, 0.85, 0.9]);
        }

        if self.gui.IsDialoguePresent() {
            let message = &self.gui.message;
            // Higher z is drawn first within each side.
            for pair in [[0usize, 1], [2, 3]] {
                let [first, second] = pair;
                let order = if message.portraits[first].pos.z >= message.portraits[second].pos.z {
                    [first, second]
                } else {
                    [second, first]
                };
                for slot in order {
                    self.DrawScreenVm(list, message.portraits[slot]);
                }
            }
            if message.textBoxVisible {
                let height = message.timer.clamp(0, 60) as f32 * 48.0 / 60.0;
                Self::DrawBar(list, ARCADE_LEFT + 16.0, 384.0, 352.0, height, [0.0, 0.0, 0.0, 0.69]);
            }
            for vm in message.introLines {
                self.DrawScreenVm(list, vm);
            }
        }

        if self.gui.fadeTimer > 0 {
            let alpha = self.gui.fadeTimer as f32 / 442.0;
            Self::DrawBar(list, ARCADE_LEFT, ARCADE_TOP, 384.0, 448.0, [1.0, 1.0, 1.0, alpha]);
        }
    }

    /// Everything that is text: dialogue, spell card, side panel and results.
    pub fn Gui_Text(&self) -> Vec<TextLine> {
        let mut lines = Vec::new();
        let mut add = |x: f32, y: f32, size: f32, color: u32, align: u32, text: Vec<u8>| {
            if !text.is_empty() {
                lines.push(TextLine { x, y, size, color, align, text });
            }
        };
        let label = |text: String| text.into_bytes();
        let game = &self.gameManager;

        let gauge = game.youkaiGauge / 100;
        let panel = [
            ("Score", format!("{}", game.score * 10)),
            ("Player", "*".repeat(game.livesRemaining.clamp(0, 8) as usize)),
            ("Spell", "*".repeat(game.bombsRemaining.clamp(0, 8) as usize)),
            ("Power", format!("{}", game.power)),
            ("Graze", format!("{}", game.graze)),
            ("Point", format!("{}/{}", game.pointItemsCollected, game.nextPointItemExtendThreshold)),
            ("Time", format!("{}/{}", game.currentTimeOrbs, game.lastSpellTimeOrbThreshold)),
            ("Gauge", format!("{gauge}%")),
        ];
        for (row, (name, value)) in panel.into_iter().enumerate() {
            let y = 72.0 + row as f32 * 30.0;
            add(432.0, y, 16.0, 0xb0b0d0, 0, label(name.to_string()));
            add(624.0, y, 16.0, 0xffffff, 1, label(value));
        }

        let message = &self.gui.message;
        if self.gui.IsDialoguePresent() {
            for line in 0..2 {
                let mut color = message.lineColors[line];
                if message.selecting && message.selectedOption != line as i32 {
                    color = 0x606060;
                }
                let y = 398.0 + line as f32 * 20.0;
                add(ARCADE_LEFT + 28.0, y, 15.0, color, 0, message.dialogueLines[line].clone());
            }
        }

        if self.spellcardActive {
            add(ARCADE_LEFT + 376.0, ARCADE_TOP + 28.0, 15.0, 0xffe0e0, 1, self.gui.spellName.clone());
        }
        let boss = self.enemyManager.bosses[0].and_then(|slot| self.enemyManager.enemies[slot].as_ref());
        if let Some(boss) = boss {
            if boss.timerCallbackThresholdFrames > 0 && self.bossPresent {
                let seconds = (boss.timerCallbackThresholdFrames - boss.bossTimer.current).max(0) / 60;
                add(ARCADE_LEFT + 376.0, ARCADE_TOP + 10.0, 14.0, 0xffffff, 1, label(format!("{seconds:02}")));
            }
        }

        let center = ARCADE_LEFT + 192.0;
        if self.gui.stageClearScreenState == 2 {
            let results = &self.gui.stageClear;
            let rows = [
                "Stage Clear".to_string(),
                format!("Clear bonus  {}", results.stageBonus),
                format!("Graze  {} x 500", results.graze),
                format!("Point  {} x 50000", results.pointItemsCollected),
                format!("Time  {} x 1000", results.timeOrbs),
                format!("Total  {}", results.total * 10),
            ];
            for (row, text) in rows.into_iter().enumerate() {
                add(center, 150.0 + row as f32 * 28.0, 18.0, 0xffffff, 2, label(text));
            }
        }
        if game.gameOver {
            add(center, 240.0, 32.0, 0xff8080, 2, label("GAME OVER".to_string()));
        }
        if self.gameCleared {
            add(center, 240.0, 32.0, 0xffffc0, 2, label("ALL CLEAR".to_string()));
        }
        lines
    }
}

/// Spell card names are stored XOR 0xAA inside the START_SPELL instruction.
pub fn DecryptSpellName(data: &[u8], offset: usize) -> Vec<u8> {
    data.iter()
        .skip(offset)
        .take(0x30)
        .map(|byte| byte ^ 0xaa)
        .take_while(|&byte| byte != 0)
        .collect()
}
