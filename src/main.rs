//! Web entry point, the counterpart of main.cpp. For now it opens a th08.dat
//! chosen by the user and plays ANM scripts; nothing is sent anywhere.

use std::cell::RefCell;

use crate::AnmManager::{AnmLoaded, AnmManager, AnmVm};
use crate::pbg::PbgArchive::PbgArchive;
use crate::pbg::PbgFile::StoreFile;
use crate::th08::{DrawList, Globals};
use crate::Global::FileSystem;

#[derive(Default)]
struct WebState {
    input: Vec<u8>,
    output: Vec<u8>,
    archive: PbgArchive,
    anmManager: AnmManager,
    anm: AnmLoaded,
    vm: AnmVm,
    quad: [f32; 22],
    stage: Option<Box<Globals>>,
    drawList: DrawList,
    /// Changes whenever a stage is loaded, so the page reloads textures.
    stageGeneration: u32,
}

thread_local! {
    static STATE: RefCell<WebState> = RefCell::new(WebState::default());
}

fn with<R>(f: impl FnOnce(&mut WebState) -> R) -> R {
    STATE.with(|state| f(&mut state.borrow_mut()))
}

/// Buffer that JavaScript fills with the file before calling th08_load.
#[no_mangle]
pub extern "C" fn th08_input_alloc(size: usize) -> *mut u8 {
    with(|state| {
        state.input = vec![0; size];
        state.input.as_mut_ptr()
    })
}

/// Returns the number of entries, or -1 if this is not a valid archive.
#[no_mangle]
pub extern "C" fn th08_load() -> i32 {
    with(|state| {
        StoreFile("th08.dat", std::mem::take(&mut state.input));
        if state.archive.Load("th08.dat") {
            state.archive.GetEntries().len() as i32
        } else {
            -1
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_entry_name(index: usize) -> usize {
    with(|state| {
        state.output = state.archive.GetEntries().get(index).map_or_else(Vec::new, |e| e.filename.clone().into_bytes());
        state.output.len()
    })
}

#[no_mangle]
pub extern "C" fn th08_entry_size(index: usize) -> u32 {
    with(|state| state.archive.GetEntries().get(index).map_or(0, |e| e.decompressedSize))
}

/// Decodes one entry and returns its length, or -1 on failure.
#[no_mangle]
pub extern "C" fn th08_extract(index: usize) -> i32 {
    with(|state| {
        let Some(name) = state.archive.GetEntries().get(index).map(|e| e.filename.clone()) else {
            return -1;
        };
        let data = state.archive.ReadDecompressEntry(&name).map(FileSystem::TryDecryptFromTable);
        match data {
            Some(data) => {
                state.output = data;
                state.output.len() as i32
            }
            None => -1,
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_output_ptr() -> *const u8 {
    with(|state| state.output.as_ptr())
}

/// Opens an archive entry as an ANM file. Returns the script count, or -1.
#[no_mangle]
pub extern "C" fn th08_anm_load(index: usize) -> i32 {
    with(|state| {
        state.anm = AnmLoaded::default();
        state.vm = AnmVm::default();
        let Some(name) = state.archive.GetEntries().get(index).map(|e| e.filename.clone()) else {
            return -1;
        };
        let data = state.archive.ReadDecompressEntry(&name).map(FileSystem::TryDecryptFromTable);
        match data.and_then(|data| state.anmManager.LoadAnm(data)) {
            Some(anm) => {
                state.anm = anm;
                state.anm.scripts.len() as i32
            }
            None => -1,
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_anm_texture_count() -> usize {
    with(|state| state.anm.textures.len())
}

/// Copies one RGBA texture to the output buffer and returns width << 16 | height.
#[no_mangle]
pub extern "C" fn th08_anm_texture(index: usize) -> u32 {
    with(|state| {
        let Some(texture) = state.anm.textures.get(index) else {
            return 0;
        };
        state.output = texture.rgba.clone();
        (texture.width as u32) << 16 | texture.height as u32
    })
}

#[no_mangle]
pub extern "C" fn th08_anm_start(script: usize) {
    with(|state| {
        state.vm = AnmVm::default();
        state.anmManager.ExecuteAnmIdx(&mut state.anm, &mut state.vm, script);
    })
}

#[no_mangle]
pub extern "C" fn th08_anm_interrupt(interrupt: i32) {
    with(|state| state.vm.pendingInterrupt = interrupt as i16)
}

/// Advances one frame.
#[no_mangle]
pub extern "C" fn th08_anm_update() {
    with(|state| {
        state.anmManager.ExecuteScript(&mut state.anm, &mut state.vm);
    })
}

/// Fills the quad buffer: 4 x (x, y, u, v), r, g, b, a, texture, blend mode.
/// Returns 0 if there is nothing to draw.
#[no_mangle]
pub extern "C" fn th08_anm_draw(originX: f32, originY: f32) -> i32 {
    with(|state| {
        let mut vm = state.vm;
        vm.pos.x += vm.pos2.x + originX;
        vm.pos.y += vm.pos2.y + originY;
        let Some(quad) = state.anmManager.Draw2D(&state.anm, &vm) else {
            return 0;
        };
        for i in 0..4 {
            let vertex = [quad.pos[i].x, quad.pos[i].y, quad.textureUV[i].x, quad.textureUV[i].y];
            state.quad[i * 4..i * 4 + 4].copy_from_slice(&vertex);
        }
        let color = quad.diffuse;
        let rest = [color.r(), color.g(), color.b(), color.a()].map(|c| f32::from(c) / 255.0);
        state.quad[16..20].copy_from_slice(&rest);
        state.quad[20] = quad.texture as f32;
        state.quad[21] = f32::from(quad.blendMode);
        1
    })
}

#[no_mangle]
pub extern "C" fn th08_anm_quad_ptr() -> *const f32 {
    with(|state| state.quad.as_ptr())
}

// Stage preview.

/// Loads stage `stage` (0 based). Returns 0, or -1 with a message in the output.
#[no_mangle]
pub extern "C" fn th08_stage_load(stage: usize, difficulty: i32, seed: u32, shotType: i32) -> i32 {
    with(|state| {
        state.stage = None;
        let mut globals = Box::new(Globals::new(seed as u16, difficulty));
        match globals.LoadStage(&mut state.archive, stage, shotType) {
            Ok(()) => {
                state.stage = Some(globals);
                state.stageGeneration += 1;
                0
            }
            Err(message) => {
                state.output = message.into_bytes();
                -1
            }
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_output_len() -> usize {
    with(|state| state.output.len())
}

#[no_mangle]
pub extern "C" fn th08_stage_file_texture_count(file: usize) -> usize {
    with(|state| {
        state
            .stage
            .as_ref()
            .and_then(|g| g.anmFiles.get(file))
            .map_or(0, |anm| anm.textures.len())
    })
}

/// Copies one texture to the output and returns width << 16 | height.
#[no_mangle]
pub extern "C" fn th08_stage_texture(file: usize, index: usize) -> u32 {
    with(|state| {
        let texture = state
            .stage
            .as_ref()
            .and_then(|g| g.anmFiles.get(file))
            .and_then(|anm| anm.textures.get(index));
        let Some(texture) = texture else {
            return 0;
        };
        state.output = texture.rgba.clone();
        (texture.width as u32) << 16 | texture.height as u32
    })
}

#[no_mangle]
pub extern "C" fn th08_stage_frame(input: u32) {
    with(|state| {
        let Some(globals) = state.stage.as_mut() else {
            return;
        };
        globals.Frame(input);
        if globals.stageFinished {
            match globals.AdvanceToNextStage(&mut state.archive) {
                Ok(()) => state.stageGeneration += 1,
                Err(message) => {
                    globals.stageFinished = false;
                    globals.gameCleared = true;
                    crate::utils::DebugPrint(&message);
                }
            }
        }
    })
}

/// Direct movement, for touch and mouse dragging.
#[no_mangle]
pub extern "C" fn th08_stage_move(dx: f32, dy: f32) {
    with(|state| {
        if let Some(globals) = state.stage.as_mut() {
            globals.player.Move(dx, dy);
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_stage_draw() {
    with(|state| {
        if let Some(globals) = state.stage.as_mut() {
            globals.Draw(&mut state.drawList);
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_vertices_ptr() -> *const f32 {
    with(|state| state.drawList.vertices.as_ptr())
}

#[no_mangle]
pub extern "C" fn th08_vertices_len() -> usize {
    with(|state| state.drawList.vertices.len())
}

#[no_mangle]
pub extern "C" fn th08_batches_ptr() -> *const f32 {
    with(|state| state.drawList.batches.as_ptr())
}

#[no_mangle]
pub extern "C" fn th08_batches_len() -> usize {
    with(|state| state.drawList.batches.len())
}

/// 0 frame, 1 enemies, 2 bullets, 3 deaths, 4 graze, 5 boss life (-1: none),
/// 6 spell card (-1: none), 7 lives, 8 bombs, 9 power, 10 score / 10,
/// 11 time orbs, 12 youkai gauge, 13 game over, 14 point items, 15 dialogue,
/// 16 stage generation, 17 game cleared, 18 stage, 19 dialogue choice open.
#[no_mangle]
pub extern "C" fn th08_stage_info(index: u32) -> i32 {
    with(|state| {
        if index == 16 {
            return state.stageGeneration as i32;
        }
        let Some(g) = state.stage.as_ref() else {
            return 0;
        };
        match index {
            0 => g.frameCounter as i32,
            1 => g.enemyManager.activeEnemyCount,
            2 => g.bulletManager.activeBulletCount,
            3 => g.player.hits as i32,
            4 => g.gameManager.graze,
            5 => g.enemyManager.bosses[0]
                .and_then(|slot| g.enemyManager.enemies[slot].as_ref())
                .map_or(-1, |boss| boss.life),
            6 => {
                if g.spellcardActive {
                    g.spellcardNumber
                } else {
                    -1
                }
            }
            7 => g.gameManager.livesRemaining,
            8 => g.gameManager.bombsRemaining,
            9 => g.gameManager.power,
            10 => g.gameManager.score.min(i64::from(i32::MAX)) as i32,
            11 => g.gameManager.currentTimeOrbs,
            12 => g.gameManager.youkaiGauge,
            13 => i32::from(g.gameManager.gameOver),
            14 => g.gameManager.pointItemsCollected,
            15 => i32::from(g.gui.IsDialoguePresent()),
            17 => i32::from(g.gameCleared),
            18 => g.currentStage as i32,
            19 => i32::from(g.gui.IsDialoguePresent() && g.gui.message.selecting),
            _ => 0,
        }
    })
}

/// Writes the text of this frame to the output and returns its length:
/// u32 count, then per line f32 x, y, size, u32 color, align, length, bytes
/// (Shift-JIS).
#[no_mangle]
pub extern "C" fn th08_stage_text() -> usize {
    with(|state| {
        let lines = state.stage.as_ref().map_or_else(Vec::new, |g| g.Gui_Text());
        let mut out = (lines.len() as u32).to_le_bytes().to_vec();
        for line in lines {
            for value in [line.x, line.y, line.size] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            for value in [line.color, line.align, line.text.len() as u32] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            out.extend_from_slice(&line.text);
        }
        state.output = out;
        state.output.len()
    })
}

/// Lists ECL features that were reached but are not ported.
#[no_mangle]
pub extern "C" fn th08_stage_unported() -> usize {
    with(|state| {
        let text = state.stage.as_ref().map_or_else(String::new, |g| {
            let items: Vec<String> = g.unported.iter().map(|(opcode, arg)| format!("{opcode}:{arg}")).collect();
            items.join(" ")
        });
        state.output = text.into_bytes();
        state.output.len()
    })
}

// Panic reporting. A panic aborts the module, so the message is kept in its own
// cell that can still be read afterwards.

thread_local! {
    static PANIC_MESSAGE: RefCell<Vec<u8>> = RefCell::new(Vec::new());
}

#[no_mangle]
pub extern "C" fn th08_init() {
    std::panic::set_hook(Box::new(|info| {
        let message = info.to_string().into_bytes();
        PANIC_MESSAGE.with(|cell| *cell.borrow_mut() = message);
    }));
}

#[no_mangle]
pub extern "C" fn th08_panic_ptr() -> *const u8 {
    PANIC_MESSAGE.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn th08_panic_len() -> usize {
    PANIC_MESSAGE.with(|cell| cell.borrow().len())
}
