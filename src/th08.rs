//! All of the original's `g_*` globals in one struct, so that the borrow
//! checker can see which parts each function touches. The managers' functions
//! are `impl Globals` blocks in the file named after the original one.

use crate::AnmManager::{AnmLoaded, AnmManager, AnmQuad, AnmVm};
use crate::BulletManager::BulletManager;
use crate::EclManager::{EclCallParameters, EclManager};
use crate::EnemyManager::EnemyManager;
use crate::GameManager::GameManager;
use crate::Global::FileSystem;
use crate::ItemManager::ItemManager;
use crate::Player::{
    g_Player1ShtFiles, g_Player2ShtFile, g_PlayerAnmFilenames, LoadShtFile, Player, PLAYER_FOCUS_MODE_FOCUSED,
    PLAYER_SHOT_HIT,
};
use crate::pbg::PbgArchive::PbgArchive;

pub const ANM_FILE_SLOT_BULLET_AND_EFFECT: usize = 0;
pub const ANM_FILE_SLOT_ENEMY_COMMON: usize = 1;
pub const ANM_FILE_SLOT_ENEMY_STAGE: usize = 2;
pub const ANM_FILE_SLOT_PLAYER: usize = 3;

pub const g_StageEnemyAnms: [&str; 9] = [
    "stg1enm.anm", "stg2enm.anm", "stg3enm.anm", "stg4aenm.anm", "stg4benm.anm",
    "stg5enm.anm", "stg6enm.anm", "stg7enm.anm", "stg8enm.anm",
];
pub const g_StageEclFiles: [&str; 9] = [
    "ecldata1.ecl", "ecldata2.ecl", "ecldata3.ecl", "ecldata4a.ecl", "ecldata4b.ecl",
    "ecldata5.ecl", "ecldata6.ecl", "ecldata7.ecl", "ecldata8.ecl",
];

/// Position of the playfield on the 640x480 screen (arcadeRegionTopLeftPos).
pub const ARCADE_LEFT: f32 = 32.0;
pub const ARCADE_TOP: f32 = 16.0;

/// Texture id used for flat coloured rectangles.
pub const TEXTURE_NONE: i32 = -1;

/// Triangles for the browser: 8 floats per vertex (x, y, u, v, r, g, b, a) and
/// 4 per batch (texture id, blend mode, first vertex, vertex count).
#[derive(Default)]
pub struct DrawList {
    pub vertices: Vec<f32>,
    pub batches: Vec<f32>,
}

impl DrawList {
    pub fn Clear(&mut self) {
        self.vertices.clear();
        self.batches.clear();
    }

    pub fn Push(&mut self, texture: i32, blendMode: u8, pos: [[f32; 2]; 4], uv: [[f32; 2]; 4], color: [f32; 4]) {
        let first = self.vertices.len() / 8;
        for corner in [0usize, 1, 2, 2, 1, 3] {
            self.vertices.extend_from_slice(&pos[corner]);
            self.vertices.extend_from_slice(&uv[corner]);
            self.vertices.extend_from_slice(&color);
        }
        let n = self.batches.len();
        if n >= 4 && self.batches[n - 4] == texture as f32 && self.batches[n - 3] == f32::from(blendMode) {
            self.batches[n - 1] += 6.0;
        } else {
            self.batches.extend_from_slice(&[texture as f32, f32::from(blendMode), first as f32, 6.0]);
        }
    }

    pub fn Rect(&mut self, x: f32, y: f32, half: f32, color: [f32; 4]) {
        let pos = [[x - half, y - half], [x + half, y - half], [x - half, y + half], [x + half, y + half]];
        self.Push(TEXTURE_NONE, 0, pos, [[0.0; 2]; 4], color);
    }
}

#[derive(Default)]
pub struct Globals {
    pub anmManager: AnmManager,
    pub anmFiles: Vec<AnmLoaded>,
    pub eclManager: EclManager,
    pub callParameters: EclCallParameters,
    pub enemyManager: EnemyManager,
    pub bulletManager: BulletManager,
    pub gameManager: GameManager,
    pub itemManager: ItemManager,
    pub player: Player,
    /// Gui::bossPresent. Timeline spawns pause while a boss is shown.
    pub bossPresent: bool,
    /// Spellcard state: only what changes bullet and damage behaviour.
    pub spellcardActive: bool,
    pub spellcardNumber: i32,
    /// ECL features that were reached but are not ported: (opcode, argument).
    pub unported: std::collections::BTreeSet<(i16, i32)>,
    pub frameCounter: u32,
    /// Slow motion: run one logic frame out of this many (0 and 1 are normal).
    pub framerateDivisor: u32,
    pub slowFrame: u32,
}

/// AnmLoaded::SetAndExecuteScriptIdx, with the file chosen by index.
pub fn SetAndExecuteScriptIdx(
    anmManager: &mut AnmManager,
    anmFiles: &mut [AnmLoaded],
    file: usize,
    vm: &mut AnmVm,
    scriptIdx: i32,
) {
    let script = anmFiles
        .get(file)
        .and_then(|anm| usize::try_from(scriptIdx).ok().and_then(|i| anm.scripts.get(i).copied()));
    let Some(script) = script else {
        *vm = AnmVm::default();
        return;
    };
    vm.anmFileIndex = file;
    vm.scriptIndex = scriptIdx;
    anmManager.SetAndExecuteScript(&mut anmFiles[file], vm, script);
}

impl Globals {
    pub fn new(seed: u16, difficulty: i32) -> Globals {
        let mut globals = Globals::default();
        globals.anmManager.rng.SetSeed(seed);
        globals.gameManager.SetDifficulty(difficulty);
        globals.anmFiles = (0..4).map(|_| AnmLoaded::default()).collect();
        globals.enemyManager.Initialize();
        globals.bulletManager.Initialize();
        globals.itemManager.Initialize();
        globals.gameManager.SetYoukaiGaugeLimits();
        globals.player.Initialize(0);
        globals
    }

    pub fn SetAnmScript(&mut self, file: usize, vm: &mut AnmVm, scriptIdx: i32) {
        SetAndExecuteScriptIdx(&mut self.anmManager, &mut self.anmFiles, file, vm, scriptIdx);
    }

    pub fn ExecuteScript(&mut self, vm: &mut AnmVm) -> bool {
        match self.anmFiles.get_mut(vm.anmFileIndex) {
            Some(anm) => self.anmManager.ExecuteScript(anm, vm),
            None => true,
        }
    }

    /// Loads the files of one stage (0 = stage 1) and of one team from th08.dat.
    pub fn LoadStage(&mut self, archive: &mut PbgArchive, stage: usize, shotType: i32) -> Result<(), String> {
        let enemyAnm = *g_StageEnemyAnms.get(stage).ok_or("bad stage number")?;
        let shotType = shotType.clamp(0, 11);
        let team = shotType as usize;
        let mut open = |name: &str| {
            FileSystem::OpenFile(archive, name, false).ok_or_else(|| format!("{name}: not found"))
        };

        let files = ["etama.anm", "enemy.anm", enemyAnm, g_PlayerAnmFilenames[team]];
        for (slot, name) in files.iter().enumerate() {
            let data = open(name)?;
            self.anmFiles[slot] = self.anmManager.LoadAnm(data).ok_or_else(|| format!("{name}: cannot load"))?;
        }
        let name = g_StageEclFiles[stage];
        if !self.eclManager.Load(open(name)?) {
            return Err(format!("{name}: unsupported ECL version"));
        }
        let shtFiles = [g_Player1ShtFiles[team], g_Player2ShtFile[team]];
        let mut loaded = Vec::new();
        for name in shtFiles {
            loaded.push(LoadShtFile(&open(name)?).ok_or_else(|| format!("{name}: cannot load"))?);
        }

        self.gameManager.shotType = shotType;
        self.gameManager.SetYoukaiGaugeLimits();
        self.gameManager.SetStage(stage);
        self.player.secondaryShtFile = loaded.pop().unwrap_or_default();
        self.player.primaryShtFile = loaded.pop().unwrap_or_default();
        self.gameManager.bombsRemaining = self.player.primaryShtFile.initialBombCount as i32;
        self.player.Initialize(shotType);
        let script = if shotType < 4 || shotType & 1 == 0 { 0 } else { 5 };
        SetAndExecuteScriptIdx(
            &mut self.anmManager,
            &mut self.anmFiles,
            ANM_FILE_SLOT_PLAYER,
            &mut self.player.mainVm,
            script,
        );
        self.BulletManager_AddedCallback();
        Ok(())
    }

    /// Draws a VM whose pos is in playfield coordinates.
    pub fn DrawVm(&self, list: &mut DrawList, mut vm: AnmVm) {
        let Some(anm) = self.anmFiles.get(vm.anmFileIndex) else {
            return;
        };
        vm.pos.x += ARCADE_LEFT;
        vm.pos.y += ARCADE_TOP;
        if let Some(quad) = self.anmManager.Draw2D(anm, &vm) {
            let file = vm.anmFileIndex;
            PushQuad(list, file, &quad);
        }
    }

    pub fn Draw(&mut self, list: &mut DrawList) {
        list.Clear();
        self.DrawBombBackground(list);
        self.EnemyManager_OnDraw(list);
        self.Player_OnDrawHighPrio(list);
        self.DrawBomb(list);
        self.DrawShots(list, PLAYER_SHOT_HIT);
        self.ItemManager_OnDraw(list);
        self.BulletManager_OnDraw(list);

        // Stands in for the focus effect that marks the hitbox.
        if self.player.focusMode == PLAYER_FOCUS_MODE_FOCUSED && !self.gameManager.gameOver {
            let x = self.player.position.x + ARCADE_LEFT;
            let y = self.player.position.y + ARCADE_TOP;
            list.Rect(x, y, 3.0, [1.0, 0.2, 0.2, 1.0]);
            list.Rect(x, y, 1.5, [1.0, 1.0, 1.0, 1.0]);
        }
    }

    /// One game frame, in chain priority order. `input` uses TH_BUTTON_* bits.
    pub fn Frame(&mut self, input: u32) {
        if self.gameManager.gameOver {
            return;
        }
        if self.framerateDivisor > 1 {
            self.slowFrame = self.slowFrame.wrapping_add(1);
            if self.slowFrame % self.framerateDivisor != 0 {
                return;
            }
        }
        self.player.input = input;
        self.gameManager.gameplayFrameCounter += 1;
        self.Player_OnUpdate();
        self.EnemyManager_OnUpdate();
        self.BulletManager_OnUpdate();
        self.ItemManager_OnUpdate();
        self.frameCounter = self.frameCounter.wrapping_add(1);
    }
}

fn PushQuad(list: &mut DrawList, file: usize, quad: &AnmQuad) {
    let pos = quad.pos.map(|p| [p.x, p.y]);
    let uv = quad.textureUV.map(|p| [p.x, p.y]);
    let c = quad.diffuse;
    let color = [c.r(), c.g(), c.b(), c.a()].map(|v| f32::from(v) / 255.0);
    list.Push((file * 256 + quad.texture) as i32, quad.blendMode, pos, uv, color);
}
