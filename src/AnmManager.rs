//! ANM loading, the script interpreter and the 2D quad setup from AnmManager.cpp.
//! Pointers into the raw file are byte offsets here.

use crate::Float3::{Float2, Float3};
use crate::Global::{AddNormalizeAngle, Rng};
use crate::Supervisor::{framerateMultiplier, ZunTimer};
use crate::ZunColor::{ZunColor, COLOR_A, COLOR_B, COLOR_G, COLOR_R, COLOR_WHITE};

pub const AnmInterp_Pos: usize = 0;
pub const AnmInterp_RGB1: usize = 1;
pub const AnmInterp_Alpha1: usize = 2;
pub const AnmInterp_Rotate: usize = 3;
pub const AnmInterp_Scale: usize = 4;
pub const AnmInterp_RGB2: usize = 5;
pub const AnmInterp_Alpha2: usize = 6;
pub const AnmInterp_Last: usize = 7;

const AnmVariable_I0: i32 = 10000;
const AnmVariable_I1: i32 = 10001;
const AnmVariable_I2: i32 = 10002;
const AnmVariable_I3: i32 = 10003;
const AnmVariable_F0: i32 = 10004;
const AnmVariable_F1: i32 = 10005;
const AnmVariable_F2: i32 = 10006;
const AnmVariable_F3: i32 = 10007;
const AnmVariable_IC0: i32 = 10008;
const AnmVariable_IC1: i32 = 10009;

/// Stops a broken script from hanging the browser tab. Not in the original.
const INSTRUCTION_BUDGET: u32 = 100_000;
const MAX_TEXTURE_SIDE: usize = 4096;
const SIZEOF_ANM_RAW_ENTRY: usize = 0x40;

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let b = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let b = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f32(data: &[u8], offset: usize) -> Option<f32> {
    read_u32(data, offset).map(f32::from_bits)
}

#[derive(Clone, Copy)]
struct AnmRawInstr {
    offset: usize,
    opcode: i16,
    instructionSize: u16,
    time: i16,
    varMask: u16,
}

impl AnmRawInstr {
    fn Read(data: &[u8], offset: usize) -> Option<AnmRawInstr> {
        Some(AnmRawInstr {
            offset,
            opcode: read_u16(data, offset)? as i16,
            instructionSize: read_u16(data, offset + 2)?,
            time: read_u16(data, offset + 4)? as i16,
            varMask: read_u16(data, offset + 6)?,
        })
    }
    fn ArgOffset(&self, n: usize) -> usize {
        self.offset + 8 + 4 * n
    }
    fn IntArg(&self, data: &[u8], n: usize) -> i32 {
        read_u32(data, self.ArgOffset(n)).unwrap_or(0) as i32
    }
    fn FloatArg(&self, data: &[u8], n: usize) -> f32 {
        read_f32(data, self.ArgOffset(n)).unwrap_or(0.0)
    }
    fn IsVar(&self, n: usize) -> bool {
        self.varMask & (1 << n) != 0
    }
}

#[derive(Clone, Copy, Default)]
pub struct AnmVm {
    pub rotation: Float3,
    pub angleVel: Float3,
    pub scale: Float2,
    pub scaleGrowth: Float2,
    pub spriteSize: Float2,
    pub uvScrollPos: Float2,
    pub currentTimeInScript: ZunTimer,
    pub waitTimer: ZunTimer,
    pub interpCurrentTimers: [ZunTimer; AnmInterp_Last],
    pub interpEndTimers: [ZunTimer; AnmInterp_Last],
    pub interpModes: [u8; AnmInterp_Last],
    pub intVar0: i32,
    pub intVar1: i32,
    pub intVar2: i32,
    pub intVar3: i32,
    pub floatVar0: f32,
    pub floatVar1: f32,
    pub floatVar2: f32,
    pub floatVar3: f32,
    pub counterVar0: i32,
    pub counterVar1: i32,
    pub uvScrollVel: Float2,
    pub color1: ZunColor,
    pub color2: ZunColor,
    pub visible: bool,
    pub flag1: bool,
    pub updateRotation: bool,
    pub updateScale: bool,
    pub blendMode: u8,
    pub usePosOffset: bool,
    pub flip: u8,
    pub anchor: u8,
    pub zWriteDisabled: bool,
    pub stopped: bool,
    pub flag15: bool,
    pub flag17: bool,
    pub flag19: bool,
    pub r#type: i16,
    pub pendingInterrupt: i16,
    pub playerBulletDrawMode: i32,
    pub pos: Float3,
    pub activeSpriteIndex: i32,
    pub scriptIndex: i32,
    pub beginningOfScript: usize,
    pub currentInstruction: Option<usize>,
    pub loadedSprite: Option<usize>,
    pub interruptReturnTime: ZunTimer,
    pub interruptReturnInstruction: Option<usize>,
    pub posInitial: Float3,
    pub posFinal: Float3,
    pub rotateInitial: Float3,
    pub rotateFinal: Float3,
    pub scaleInitial: Float2,
    pub scaleFinal: Float2,
    pub color1Initial: ZunColor,
    pub color1Final: ZunColor,
    pub color2Initial: ZunColor,
    pub color2Final: ZunColor,
    pub pos2: Float3,
    pub timeOfLastSpriteSet: i32,
    /// Which loaded ANM file this VM plays from (`anmFile` in the original).
    pub anmFileIndex: usize,
}

impl AnmVm {
    pub fn StartColor1AlphaInterpolation(&mut self, duration: i32, mode: u8, initial: u8, last: u8) {
        self.interpCurrentTimers[AnmInterp_Alpha1].SetCurrent(0);
        self.interpEndTimers[AnmInterp_Alpha1].SetCurrent(duration);
        self.interpModes[AnmInterp_Alpha1] = mode;
        self.color1Initial.Set(COLOR_A, initial);
        self.color1Final.Set(COLOR_A, last);
    }

    /// AnmVmBase::Initialize: clears the base part only; pos and later fields stay.
    pub fn Initialize(&mut self) {
        let old = *self;
        *self = AnmVm {
            pos: old.pos,
            activeSpriteIndex: old.activeSpriteIndex,
            scriptIndex: old.scriptIndex,
            beginningOfScript: old.beginningOfScript,
            currentInstruction: old.currentInstruction,
            loadedSprite: old.loadedSprite,
            interruptReturnTime: old.interruptReturnTime,
            interruptReturnInstruction: old.interruptReturnInstruction,
            posInitial: old.posInitial,
            posFinal: old.posFinal,
            rotateInitial: old.rotateInitial,
            rotateFinal: old.rotateFinal,
            scaleInitial: old.scaleInitial,
            scaleFinal: old.scaleFinal,
            color1Initial: old.color1Initial,
            color1Final: old.color1Final,
            color2Initial: old.color2Initial,
            color2Final: old.color2Final,
            pos2: old.pos2,
            timeOfLastSpriteSet: old.timeOfLastSpriteSet,
            anmFileIndex: old.anmFileIndex,
            ..AnmVm::default()
        };
        self.scale = Float2 { x: 1.0, y: 1.0 };
        self.color1.d3dColor = COLOR_WHITE;
        self.visible = true;
        self.flag1 = true;
        self.updateRotation = true;
        self.currentTimeInScript.Initialize();
    }

    pub fn GetFloatVar(&self, varId: f32) -> f32 {
        match varId as i32 {
            AnmVariable_I0 => self.intVar0 as f32,
            AnmVariable_I1 => self.intVar1 as f32,
            AnmVariable_I2 => self.intVar2 as f32,
            AnmVariable_I3 => self.intVar3 as f32,
            AnmVariable_F0 => self.floatVar0,
            AnmVariable_F1 => self.floatVar1,
            AnmVariable_F2 => self.floatVar2,
            AnmVariable_F3 => self.floatVar3,
            AnmVariable_IC0 => self.counterVar0 as f32,
            AnmVariable_IC1 => self.counterVar1 as f32,
            _ => varId,
        }
    }

    pub fn GetIntVar(&self, varId: i32) -> i32 {
        match varId {
            AnmVariable_I0 => self.intVar0,
            AnmVariable_I1 => self.intVar1,
            AnmVariable_I2 => self.intVar2,
            AnmVariable_I3 => self.intVar3,
            AnmVariable_F0 => self.floatVar0 as i32,
            AnmVariable_F1 => self.floatVar1 as i32,
            AnmVariable_F2 => self.floatVar2 as i32,
            AnmVariable_F3 => self.floatVar3 as i32,
            AnmVariable_IC0 => self.counterVar0,
            AnmVariable_IC1 => self.counterVar1,
            _ => varId,
        }
    }

    fn GetFloatVarPtr(&mut self, varId: f32) -> Option<&mut f32> {
        match varId as i32 {
            AnmVariable_F0 => Some(&mut self.floatVar0),
            AnmVariable_F1 => Some(&mut self.floatVar1),
            AnmVariable_F2 => Some(&mut self.floatVar2),
            AnmVariable_F3 => Some(&mut self.floatVar3),
            _ => None,
        }
    }

    fn GetIntVarPtr(&mut self, varId: i32) -> Option<&mut i32> {
        match varId {
            AnmVariable_I0 => Some(&mut self.intVar0),
            AnmVariable_I1 => Some(&mut self.intVar1),
            AnmVariable_I2 => Some(&mut self.intVar2),
            AnmVariable_I3 => Some(&mut self.intVar3),
            AnmVariable_IC0 => Some(&mut self.counterVar0),
            AnmVariable_IC1 => Some(&mut self.counterVar1),
            _ => None,
        }
    }

    /// `*GET_INT_VAR_PTR(n)`: a variable, or the instruction's own argument.
    fn IntRef(&mut self, data: &[u8], instr: &AnmRawInstr, n: usize) -> i32 {
        let raw = instr.IntArg(data, n);
        if instr.IsVar(n) {
            if let Some(var) = self.GetIntVarPtr(raw) {
                return *var;
            }
        }
        raw
    }

    fn SetIntRef(&mut self, data: &mut [u8], instr: &AnmRawInstr, n: usize, value: i32) {
        let raw = instr.IntArg(data, n);
        if instr.IsVar(n) {
            if let Some(var) = self.GetIntVarPtr(raw) {
                *var = value;
                return;
            }
        }
        // The original overwrites the script's immediate, shared by all VMs.
        let offset = instr.ArgOffset(n);
        if let Some(target) = data.get_mut(offset..offset + 4) {
            target.copy_from_slice(&value.to_le_bytes());
        }
    }

    fn FloatRef(&mut self, data: &[u8], instr: &AnmRawInstr, n: usize) -> f32 {
        let raw = instr.FloatArg(data, n);
        if instr.IsVar(n) {
            if let Some(var) = self.GetFloatVarPtr(raw) {
                return *var;
            }
        }
        raw
    }

    fn SetFloatRef(&mut self, data: &mut [u8], instr: &AnmRawInstr, n: usize, value: f32) {
        let raw = instr.FloatArg(data, n);
        if instr.IsVar(n) {
            if let Some(var) = self.GetFloatVarPtr(raw) {
                *var = value;
                return;
            }
        }
        let offset = instr.ArgOffset(n);
        if let Some(target) = data.get_mut(offset..offset + 4) {
            target.copy_from_slice(&value.to_le_bytes());
        }
    }
}

pub struct AnmTexture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Default)]
pub struct AnmLoadedSprite {
    pub texture: usize,
    pub uvStart: Float2,
    pub uvEnd: Float2,
    pub heightPx: f32,
    pub widthPx: f32,
}

#[derive(Default)]
pub struct AnmLoaded {
    pub rawData: Vec<u8>,
    pub sprites: Vec<AnmLoadedSprite>,
    /// Offsets of each script's first instruction in `rawData`.
    pub scripts: Vec<usize>,
    pub textures: Vec<AnmTexture>,
}

impl AnmLoaded {
    pub fn SetSprite(&self, vm: &mut AnmVm, spriteIdx: i32) -> bool {
        let Some(sprite) = usize::try_from(spriteIdx).ok().and_then(|i| self.sprites.get(i)) else {
            return false;
        };
        vm.activeSpriteIndex = spriteIdx;
        vm.loadedSprite = Some(spriteIdx as usize);
        vm.spriteSize = Float2 { x: sprite.widthPx, y: sprite.heightPx };
        true
    }
}

/// Textured quad in screen pixels: top left, top right, bottom left, bottom right.
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmQuad {
    pub pos: [Float2; 4],
    pub textureUV: [Float2; 4],
    pub diffuse: ZunColor,
    pub blendMode: u8,
    pub texture: usize,
}

/// Index into g_TextureFormatD3D8Mapping to RGBA8.
pub fn CreateTextureFromAnm(width: usize, height: usize, format: u16, pixels: &[u8]) -> Option<AnmTexture> {
    let bytesPerPixel = match format {
        0 | 1 => 4,
        2 | 3 | 5 => 2,
        4 => 3,
        _ => return None,
    };
    if width > MAX_TEXTURE_SIDE || height > MAX_TEXTURE_SIDE {
        return None;
    }
    let pixels = pixels.get(..width * height * bytesPerPixel)?;
    let expand5 = |v: u16| ((v << 3) | (v >> 2)) as u8;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for p in pixels.chunks_exact(bytesPerPixel) {
        let color: [u8; 4] = match format {
            0 | 1 => [p[2], p[1], p[0], p[3]],
            4 => [p[2], p[1], p[0], 255],
            _ => {
                let v = u16::from_le_bytes([p[0], p[1]]);
                match format {
                    2 => [
                        expand5((v >> 10) & 31),
                        expand5((v >> 5) & 31),
                        expand5(v & 31),
                        if v & 0x8000 != 0 { 255 } else { 0 },
                    ],
                    3 => {
                        let green = (v >> 5) & 63;
                        [expand5(v >> 11), ((green << 2) | (green >> 4)) as u8, expand5(v & 31), 255]
                    }
                    _ => {
                        let n = |shift: u16| (((v >> shift) & 15) * 17) as u8;
                        [n(8), n(4), n(0), n(12)]
                    }
                }
            }
        };
        rgba.extend_from_slice(&color);
    }
    Some(AnmTexture { width, height, rgba })
}

#[derive(Default)]
pub struct AnmManager {
    pub scriptsExecutedThisFrame: u32,
    /// g_Rng in the original.
    pub rng: Rng,
}

impl AnmManager {
    pub fn LoadAnm(&self, rawData: Vec<u8>) -> Option<AnmLoaded> {
        let mut anmLoaded = AnmLoaded::default();
        let mut entry = 0usize;
        loop {
            self.LoadTextureData(&mut anmLoaded, &rawData, entry)?;
            let nextOffset = read_u32(&rawData, entry + 56)? as usize;
            if nextOffset == 0 {
                break;
            }
            entry = entry.checked_add(nextOffset).filter(|&next| next < rawData.len())?;
        }
        anmLoaded.rawData = rawData;
        Some(anmLoaded)
    }

    fn LoadTextureData(&self, anmLoaded: &mut AnmLoaded, data: &[u8], entry: usize) -> Option<()> {
        let field = |offset: usize| read_u32(data, entry + offset);
        let numSprites = field(0)? as usize;
        let numScripts = field(4)? as usize;
        let width = field(12)? as usize;
        let height = field(16)? as usize;
        let nameOffset = field(28)? as usize;
        let version = field(40)?;
        let textureOffset = field(48)? as usize;
        let hasData = *data.get(entry + 52)? != 0;
        if version != 3 {
            return None;
        }

        let texture = if hasData {
            let header = entry.checked_add(textureOffset)?;
            if data.get(header..header + 4)? != b"THTX" {
                return None;
            }
            let format = read_u16(data, header + 6)?;
            let w = read_u16(data, header + 8)? as usize;
            let h = read_u16(data, header + 10)? as usize;
            CreateTextureFromAnm(w, h, format, data.get(header + 16..)?)?
        } else {
            // '@' entries are render targets and start empty. External image
            // files are not supported yet and are left empty too.
            data.get(entry.checked_add(nameOffset)?)?;
            if width > MAX_TEXTURE_SIDE || height > MAX_TEXTURE_SIDE {
                return None;
            }
            AnmTexture { width, height, rgba: vec![0; width * height * 4] }
        };

        let textureIndex = anmLoaded.textures.len();
        let surfaceWidth = texture.width as f32;
        let surfaceHeight = texture.height as f32;
        anmLoaded.textures.push(texture);
        let scaleX = surfaceWidth / width as f32;
        let scaleY = surfaceHeight / height as f32;

        let mut currentOffset = entry + SIZEOF_ANM_RAW_ENTRY;
        for _ in 0..numSprites {
            let raw = entry.checked_add(read_u32(data, currentOffset)? as usize)?;
            let x = read_f32(data, raw + 4)?;
            let y = read_f32(data, raw + 8)?;
            let w = read_f32(data, raw + 12)?;
            let h = read_f32(data, raw + 16)?;
            anmLoaded.sprites.push(AnmLoadedSprite {
                texture: textureIndex,
                uvStart: Float2 { x: x * scaleX / surfaceWidth, y: y * scaleY / surfaceHeight },
                uvEnd: Float2 { x: (x + w) * scaleX / surfaceWidth, y: (y + h) * scaleY / surfaceHeight },
                widthPx: w,
                heightPx: h,
            });
            currentOffset += 4;
        }

        for _ in 0..numScripts {
            let offset = read_u32(data, currentOffset + 4)? as usize;
            anmLoaded.scripts.push(entry.checked_add(offset)?);
            currentOffset += 8;
        }
        Some(())
    }

    pub fn ExecuteAnmIdx(&mut self, anm: &mut AnmLoaded, vm: &mut AnmVm, scriptIdx: usize) -> bool {
        let Some(&script) = anm.scripts.get(scriptIdx) else {
            return false;
        };
        vm.scriptIndex = scriptIdx as i32;
        vm.pos = Float3::default();
        vm.pos2 = Float3::default();
        self.SetAndExecuteScript(anm, vm, script);
        true
    }

    pub fn SetAndExecuteScript(&mut self, anm: &mut AnmLoaded, vm: &mut AnmVm, beginningOfScript: usize) {
        vm.Initialize();
        vm.flip = 0;
        vm.beginningOfScript = beginningOfScript;
        vm.currentInstruction = Some(beginningOfScript);
        vm.currentTimeInScript.SetCurrent(0);
        vm.visible = false;
        self.ExecuteScript(anm, vm);
    }

    /// Returns true once the script has ended.
    pub fn ExecuteScript(&mut self, anm: &mut AnmLoaded, vm: &mut AnmVm) -> bool {
        if vm.currentInstruction.is_none() {
            return true;
        }
        if vm.flag19 {
            return false;
        }
        if !self.RunInstructions(anm, vm) {
            vm.currentInstruction = None;
            return true;
        }
        self.UpdateVm(vm);
        false
    }

    /// The instruction loop of ExecuteScript. False means the script ended.
    fn RunInstructions(&mut self, anm: &mut AnmLoaded, vm: &mut AnmVm) -> bool {
        let mut handleInterrupt = vm.pendingInterrupt != 0;

        for _ in 0..INSTRUCTION_BUDGET {
            if handleInterrupt {
                handleInterrupt = false;
                if self.HandleInterrupt(&anm.rawData, vm) {
                    continue;
                }
                vm.currentTimeInScript.Decrement(1);
                return true;
            }

            let Some(position) = vm.currentInstruction else {
                return false;
            };
            let Some(instruction) = AnmRawInstr::Read(&anm.rawData, position) else {
                return false;
            };
            if i32::from(instruction.time) > vm.currentTimeInScript.current {
                return true;
            }

            macro_rules! int_arg {
                ($n:expr) => {
                    instruction.IntArg(&anm.rawData, $n)
                };
            }
            macro_rules! int_var {
                ($n:expr) => {
                    if instruction.IsVar($n) { vm.GetIntVar(int_arg!($n)) } else { int_arg!($n) }
                };
            }
            macro_rules! float_var {
                ($n:expr) => {{
                    let raw = instruction.FloatArg(&anm.rawData, $n);
                    if instruction.IsVar($n) { vm.GetFloatVar(raw) } else { raw }
                }};
            }
            macro_rules! float3 {
                ($n:expr) => {
                    Float3::new(float_var!($n), float_var!($n + 1), float_var!($n + 2))
                };
            }
            // `*ptr(0) = value`
            macro_rules! set_int {
                ($value:expr) => {{
                    let value = $value;
                    vm.SetIntRef(&mut anm.rawData, &instruction, 0, value);
                }};
            }
            macro_rules! set_float {
                ($value:expr) => {{
                    let value = $value;
                    vm.SetFloatRef(&mut anm.rawData, &instruction, 0, value);
                }};
            }
            // `*ptr(0) op= GET_VAR(1)`
            macro_rules! int_assign {
                ($op:ident) => {{
                    let left = vm.IntRef(&anm.rawData, &instruction, 0);
                    let right = int_var!(1);
                    // Division by zero leaves the value alone instead of crashing.
                    set_int!(left.$op(right).unwrap_or(left));
                }};
            }
            macro_rules! float_assign {
                ($op:tt) => {{
                    let left = vm.FloatRef(&anm.rawData, &instruction, 0);
                    let right = float_var!(1);
                    set_float!(left $op right);
                }};
            }
            macro_rules! jump {
                ($offset:expr, $time:expr) => {{
                    let target = vm.beginningOfScript.wrapping_add(int_arg!($offset) as usize);
                    vm.currentTimeInScript.SetCurrent(int_arg!($time));
                    vm.currentInstruction = Some(target);
                    continue;
                }};
            }
            macro_rules! jump_if {
                ($condition:expr) => {
                    if $condition {
                        jump!(2, 3);
                    }
                };
            }
            macro_rules! color_time {
                ($interp:ident, $color:ident, $initial:ident, $final_:ident) => {{
                    vm.interpCurrentTimers[$interp].SetCurrent(0);
                    vm.interpEndTimers[$interp].SetCurrent(int_var!(0));
                    vm.interpModes[$interp] = int_arg!(1) as u8;
                    for (n, channel) in [COLOR_R, COLOR_G, COLOR_B].into_iter().enumerate() {
                        vm.$initial.Set(channel, vm.$color.Get(channel));
                        vm.$final_.Set(channel, int_var!(2 + n) as u8);
                    }
                }};
            }
            macro_rules! alpha_time {
                ($interp:ident, $color:ident, $initial:ident, $final_:ident) => {{
                    vm.interpCurrentTimers[$interp].SetCurrent(0);
                    vm.interpEndTimers[$interp].SetCurrent(int_var!(0));
                    vm.interpModes[$interp] = int_arg!(1) as u8;
                    vm.$initial.Set(COLOR_A, vm.$color.Get(COLOR_A));
                    vm.$final_.Set(COLOR_A, int_var!(2) as u8);
                }};
            }
            macro_rules! pos_time {
                ($mode:expr) => {{
                    vm.interpModes[AnmInterp_Pos] = $mode;
                    vm.posInitial = if vm.usePosOffset { vm.pos2 } else { vm.pos };
                    vm.posFinal = float3!(0);
                    vm.interpEndTimers[AnmInterp_Pos].SetCurrent(int_var!(3));
                    vm.interpCurrentTimers[AnmInterp_Pos].SetCurrent(0);
                }};
            }

            match instruction.opcode {
                // EndOfScript, Delete
                -1 | 1 => {
                    vm.visible = false;
                    return false;
                }
                // Static
                2 => return false,
                // Sprite
                3 => {
                    vm.visible = true;
                    let sprite = int_var!(0);
                    anm.SetSprite(vm, sprite);
                    vm.timeOfLastSpriteSet = vm.currentTimeInScript.current;
                }
                // Jmp
                4 => jump!(0, 1),
                // JmpDec
                5 => {
                    let value = vm.IntRef(&anm.rawData, &instruction, 0).wrapping_sub(1);
                    set_int!(value);
                    if int_var!(0) > 0 {
                        jump!(1, 2);
                    }
                }
                // Pos
                6 => {
                    let value = float3!(0);
                    if vm.usePosOffset {
                        vm.pos2 = value;
                    } else {
                        vm.pos = value;
                    }
                }
                // Scale
                7 => {
                    vm.scale = Float2 { x: float_var!(0), y: float_var!(1) };
                    vm.updateScale = true;
                }
                // Alpha, Color
                8 => vm.color1.Set(COLOR_A, int_var!(0) as u8),
                9 => {
                    vm.color1.Set(COLOR_R, int_var!(0) as u8);
                    vm.color1.Set(COLOR_G, int_var!(1) as u8);
                    vm.color1.Set(COLOR_B, int_var!(2) as u8);
                }
                // FlipX, FlipY
                10 => {
                    vm.flip ^= 1;
                    vm.scale.x *= -1.0;
                    vm.updateScale = true;
                }
                11 => {
                    vm.flip ^= 2;
                    vm.scale.y *= -1.0;
                    vm.updateScale = true;
                }
                // Rotate, AngularVelocity
                12 => {
                    vm.rotation = float3!(0);
                    vm.updateRotation = true;
                }
                13 => {
                    vm.angleVel = float3!(0);
                    vm.updateRotation = true;
                }
                // ScaleGrowth
                14 => vm.scaleGrowth = Float2 { x: float_var!(0), y: float_var!(1) },
                // AlphaTimeLinear
                15 => {
                    vm.color1Initial.Set(COLOR_A, vm.color1.Get(COLOR_A));
                    vm.color1Final.Set(COLOR_A, int_arg!(0) as u8);
                    vm.interpCurrentTimers[AnmInterp_Alpha1].SetCurrent(0);
                    vm.interpEndTimers[AnmInterp_Alpha1].SetCurrent(int_var!(1));
                    vm.interpModes[AnmInterp_Alpha1] = 0;
                }
                // AdditiveBlendMode
                16 => vm.blendMode = u8::from(int_arg!(0) != 0),
                // PosTimeLinear, PosTimeDecel, PosTimeDecel2
                17 => pos_time!(0),
                18 => pos_time!(4),
                19 => pos_time!(6),
                // StopHide, Stop
                20 | 23 => {
                    if instruction.opcode == 23 {
                        vm.visible = false;
                    }
                    if vm.pendingInterrupt == 0 {
                        vm.stopped = true;
                        vm.currentTimeInScript.Decrement(1);
                        return true;
                    }
                    handleInterrupt = true;
                    continue;
                }
                // AnchorTopLeft, PosMode, Ins25
                22 => vm.anchor = 3,
                24 => vm.usePosOffset = int_arg!(0) & 1 != 0,
                25 => vm.r#type = int_arg!(0) as i16,
                // AddU, AddV
                26 => vm.uvScrollPos.x = WrapUv(vm.uvScrollPos.x + float_var!(0)),
                27 => vm.uvScrollPos.y = WrapUv(vm.uvScrollPos.y + float_var!(0)),
                // Visible
                28 => vm.visible = int_arg!(0) & 1 != 0,
                // ScaleTimeLinear
                29 => {
                    vm.interpCurrentTimers[AnmInterp_Scale].SetCurrent(0);
                    vm.interpEndTimers[AnmInterp_Scale].SetCurrent(int_var!(2));
                    vm.interpModes[AnmInterp_Scale] = 0;
                    vm.scaleInitial = vm.scale;
                    vm.scaleFinal = Float2 { x: float_var!(0), y: float_var!(1) };
                }
                // ZWriteDisable, Ins31
                30 => vm.zWriteDisabled = int_arg!(0) & 1 != 0,
                31 => vm.flag15 = int_arg!(0) & 1 != 0,
                // PosTime
                32 => {
                    vm.interpCurrentTimers[AnmInterp_Pos].SetCurrent(0);
                    vm.interpEndTimers[AnmInterp_Pos].SetCurrent(int_var!(0));
                    vm.interpModes[AnmInterp_Pos] = int_arg!(1) as u8;
                    vm.posInitial = if vm.usePosOffset { vm.pos2 } else { vm.pos };
                    vm.posFinal = float3!(2);
                }
                // ColorTime, AlphaTime
                33 => color_time!(AnmInterp_RGB1, color1, color1Initial, color1Final),
                34 => alpha_time!(AnmInterp_Alpha1, color1, color1Initial, color1Final),
                // RotateTime
                35 => {
                    vm.interpCurrentTimers[AnmInterp_Rotate].SetCurrent(0);
                    vm.interpEndTimers[AnmInterp_Rotate].SetCurrent(int_var!(0));
                    vm.interpModes[AnmInterp_Rotate] = int_arg!(1) as u8;
                    vm.rotateInitial = vm.rotation;
                    vm.rotateFinal = float3!(2);
                    vm.updateRotation = true;
                }
                // ScaleTime
                36 => {
                    vm.interpCurrentTimers[AnmInterp_Scale].SetCurrent(0);
                    vm.interpEndTimers[AnmInterp_Scale].SetCurrent(int_var!(0));
                    vm.interpModes[AnmInterp_Scale] = int_arg!(1) as u8;
                    vm.scaleInitial = vm.scale;
                    vm.scaleFinal = Float2 { x: float_var!(2), y: float_var!(3) };
                    vm.updateScale = true;
                }
                // ISet, FSet
                37 => set_int!(int_var!(1)),
                38 => set_float!(float_var!(1)),
                39 => int_assign!(wrapping_add_some),
                40 => float_assign!(+),
                41 => int_assign!(wrapping_sub_some),
                42 => float_assign!(-),
                43 => int_assign!(wrapping_mul_some),
                44 => float_assign!(*),
                45 => int_assign!(checked_div),
                46 => float_assign!(/),
                47 => int_assign!(checked_rem),
                // FMod reads arguments 0 and 1, unlike the others (as in ZUN's code).
                48 => set_float!(float_var!(0) % float_var!(1)),
                49 => set_int!(int_var!(1).wrapping_add(int_var!(2))),
                50 => set_float!(float_var!(1) + float_var!(2)),
                51 => set_int!(int_var!(1).wrapping_sub(int_var!(2))),
                52 => set_float!(float_var!(1) - float_var!(2)),
                53 => set_int!(int_var!(1).wrapping_mul(int_var!(2))),
                54 => set_float!(float_var!(1) * float_var!(2)),
                55 => set_int!(int_var!(1).checked_div(int_var!(2)).unwrap_or(0)),
                56 => set_float!(float_var!(1) / float_var!(2)),
                57 => set_int!(int_var!(1).checked_rem(int_var!(2)).unwrap_or(0)),
                58 => set_float!(float_var!(1) % float_var!(2)),
                // ISetRand, FSetRand
                59 => {
                    let range = int_var!(1) as u32;
                    set_int!(self.rng.GetRandomU32InRange(range) as i32)
                }
                60 => {
                    let range = float_var!(1);
                    set_float!(self.rng.GetRandomF32InRange(range))
                }
                61 => set_float!(float_var!(1).sin()),
                62 => set_float!(float_var!(1).cos()),
                63 => set_float!(float_var!(1).tan()),
                64 => set_float!(float_var!(1).acos()),
                65 => set_float!(float_var!(1).atan()),
                66 => set_float!(AddNormalizeAngle(float_var!(0), 0.0)),
                // Conditional jumps
                67 => jump_if!(int_var!(0) == int_var!(1)),
                68 => jump_if!(float_var!(0) == float_var!(1)),
                69 => jump_if!(int_var!(0) != int_var!(1)),
                70 => jump_if!(float_var!(0) != float_var!(1)),
                71 => jump_if!(int_var!(0) < int_var!(1)),
                72 => jump_if!(float_var!(0) < float_var!(1)),
                73 => jump_if!(int_var!(0) <= int_var!(1)),
                74 => jump_if!(float_var!(0) <= float_var!(1)),
                75 => jump_if!(int_var!(0) > int_var!(1)),
                76 => jump_if!(float_var!(0) > float_var!(1)),
                77 => jump_if!(int_var!(0) >= int_var!(1)),
                78 => jump_if!(float_var!(0) >= float_var!(1)),
                // Wait
                79 => {
                    if vm.waitTimer.current == 0 {
                        vm.waitTimer.SetCurrent(int_var!(0));
                    } else {
                        vm.waitTimer.Decrement(1);
                    }
                    if vm.waitTimer.current <= 0 {
                        vm.waitTimer.SetCurrent(0);
                    } else {
                        vm.currentTimeInScript.Decrement(1);
                        return true;
                    }
                }
                // UScroll, VScroll
                80 => vm.uvScrollVel.x = float_var!(0),
                81 => vm.uvScrollVel.y = float_var!(0),
                // BlendMode, SetPlayerBulletDrawMode
                82 => vm.blendMode = (int_arg!(0) & 3) as u8,
                83 => vm.playerBulletDrawMode = int_arg!(0),
                // Color2, Alpha2, Color2Time, Alpha2Time
                84 => {
                    vm.color2.Set(COLOR_R, int_var!(0) as u8);
                    vm.color2.Set(COLOR_G, int_var!(1) as u8);
                    vm.color2.Set(COLOR_B, int_var!(2) as u8);
                }
                85 => vm.color2.Set(COLOR_A, int_var!(0) as u8),
                86 => color_time!(AnmInterp_RGB2, color2, color2Initial, color2Final),
                87 => alpha_time!(AnmInterp_Alpha2, color2, color2Initial, color2Final),
                // Ins88: second byte of the argument
                88 => vm.flag17 = (int_arg!(0) >> 8) & 1 != 0,
                // ReturnFromInterrupt
                89 => {
                    vm.currentTimeInScript = vm.interruptReturnTime;
                    vm.currentInstruction = vm.interruptReturnInstruction;
                    continue;
                }
                _ => {}
            }

            vm.currentInstruction = Some(position + usize::from(instruction.instructionSize));
        }
        false
    }

    /// The `handleInterrupt:` label. False if no label matches.
    fn HandleInterrupt(&mut self, data: &[u8], vm: &mut AnmVm) -> bool {
        let wanted = i32::from(vm.pendingInterrupt);
        let mut fallback = None;
        let mut position = vm.beginningOfScript;
        let mut found = None;
        for _ in 0..INSTRUCTION_BUDGET {
            let Some(instruction) = AnmRawInstr::Read(data, position) else {
                break;
            };
            if instruction.opcode == 21 && wanted == instruction.IntArg(data, 0) {
                found = Some(instruction);
                break;
            }
            if instruction.opcode == -1 {
                break;
            }
            if instruction.opcode == 21 && instruction.IntArg(data, 0) == -1 {
                fallback = Some(instruction);
            }
            position += usize::from(instruction.instructionSize);
        }

        vm.pendingInterrupt = 0;
        vm.stopped = false;

        let Some(label) = found.or(fallback) else {
            return false;
        };
        vm.interruptReturnTime = vm.currentTimeInScript;
        vm.interruptReturnInstruction = vm.currentInstruction;
        let next = label.offset + usize::from(label.instructionSize);
        let Some(instruction) = AnmRawInstr::Read(data, next) else {
            return false;
        };
        vm.currentInstruction = Some(next);
        vm.currentTimeInScript.SetCurrent(i32::from(instruction.time));
        vm.visible = true;
        true
    }

    /// Everything after the `stop:` label.
    fn UpdateVm(&mut self, vm: &mut AnmVm) {
        if vm.angleVel.x != 0.0 {
            vm.rotation.x = AddNormalizeAngle(vm.rotation.x, framerateMultiplier * vm.angleVel.x);
            vm.updateRotation = true;
        }
        if vm.angleVel.y != 0.0 {
            vm.rotation.y = AddNormalizeAngle(vm.rotation.y, framerateMultiplier * vm.angleVel.y);
            vm.updateRotation = true;
        }
        if vm.angleVel.z != 0.0 {
            vm.rotation.z = AddNormalizeAngle(vm.rotation.z, framerateMultiplier * vm.angleVel.z);
            vm.updateRotation = true;
        }

        for i in 0..AnmInterp_Last {
            if vm.interpEndTimers[i].current <= 0 {
                continue;
            }
            vm.interpCurrentTimers[i].Tick();
            let mut interp = if vm.interpCurrentTimers[i].current >= vm.interpEndTimers[i].current {
                vm.interpEndTimers[i].SetCurrent(0);
                1.0
            } else {
                vm.interpCurrentTimers[i].current as f32 / vm.interpEndTimers[i].current as f32
            };
            let rest = 1.0 - interp;
            interp = match vm.interpModes[i] {
                1 => interp * interp,
                2 => interp * interp * interp,
                3 => (interp * interp) * (interp * interp),
                4 => 1.0 - rest * rest,
                5 => 1.0 - rest * rest * rest,
                6 => 1.0 - (rest * rest) * (rest * rest),
                _ => interp,
            };

            let lerp = |from: f32, to: f32| interp * (to - from) + from;
            let lerp3 = |a: Float3, b: Float3| Float3::new(lerp(a.x, b.x), lerp(a.y, b.y), lerp(a.z, b.z));
            let lerpColor = |color: &mut ZunColor, from: ZunColor, to: ZunColor, channel: usize| {
                let value = lerp(f32::from(from.Get(channel)), f32::from(to.Get(channel)));
                color.Set(channel, value as i32 as u8);
            };

            match i {
                AnmInterp_Pos => {
                    let value = lerp3(vm.posInitial, vm.posFinal);
                    if vm.usePosOffset {
                        vm.pos2 = value;
                    } else {
                        vm.pos = value;
                    }
                }
                AnmInterp_RGB1 => {
                    for c in [COLOR_R, COLOR_G, COLOR_B] {
                        lerpColor(&mut vm.color1, vm.color1Initial, vm.color1Final, c);
                    }
                }
                AnmInterp_Alpha1 => lerpColor(&mut vm.color1, vm.color1Initial, vm.color1Final, COLOR_A),
                AnmInterp_RGB2 => {
                    for c in [COLOR_R, COLOR_G, COLOR_B] {
                        lerpColor(&mut vm.color2, vm.color2Initial, vm.color2Final, c);
                    }
                }
                AnmInterp_Alpha2 => lerpColor(&mut vm.color2, vm.color2Initial, vm.color2Final, COLOR_A),
                AnmInterp_Rotate => {
                    let (from, to) = (vm.rotateInitial, vm.rotateFinal);
                    vm.rotation.x = AddNormalizeAngle((to.x - from.x) * interp, from.x);
                    vm.rotation.y = AddNormalizeAngle((to.y - from.y) * interp, from.y);
                    vm.rotation.z = AddNormalizeAngle((to.z - from.z) * interp, from.z);
                    vm.updateRotation = true;
                }
                AnmInterp_Scale => {
                    vm.scale.x = lerp(vm.scaleInitial.x, vm.scaleFinal.x);
                    vm.scale.y = lerp(vm.scaleInitial.y, vm.scaleFinal.y);
                    vm.updateScale = true;
                }
                _ => {}
            }
        }

        if vm.scaleGrowth.y != 0.0 {
            vm.scale.y += framerateMultiplier * vm.scaleGrowth.y;
            vm.updateScale = true;
        }
        if vm.scaleGrowth.x != 0.0 {
            vm.scale.x += framerateMultiplier * vm.scaleGrowth.x;
            vm.updateScale = true;
            vm.updateRotation = true;
        }

        vm.uvScrollPos.x = WrapUv(vm.uvScrollPos.x + vm.uvScrollVel.x);
        vm.uvScrollPos.y = WrapUv(vm.uvScrollPos.y + vm.uvScrollVel.y);

        vm.currentTimeInScript.Tick();
        self.scriptsExecutedThisFrame = self.scriptsExecutedThisFrame.wrapping_add(1);
    }

    pub fn DrawNoRotation(&self, anm: &AnmLoaded, vm: &AnmVm) -> Option<AnmQuad> {
        if !vm.visible || !vm.flag1 || vm.color1.Get(COLOR_A) == 0 {
            return None;
        }
        let halfWidth = vm.spriteSize.x * vm.scale.x / 2.0;
        let halfHeight = vm.spriteSize.y * vm.scale.y / 2.0;
        let (left, right) = if vm.anchor & 1 == 0 {
            (vm.pos.x - halfWidth, vm.pos.x + halfWidth)
        } else {
            (vm.pos.x, halfWidth + vm.pos.x + halfWidth)
        };
        let (top, bottom) = if vm.anchor & 2 == 0 {
            (vm.pos.y - halfHeight, vm.pos.y + halfHeight)
        } else {
            (vm.pos.y, halfHeight + vm.pos.y + halfHeight)
        };
        // Rounded as in DrawInner. Its extra -0.5 is a Direct3D 8 pixel
        // convention that WebGL does not need.
        let (left, right) = (left.round_ties_even(), right.round_ties_even());
        let (top, bottom) = (top.round_ties_even(), bottom.round_ties_even());
        let pos = [
            Float2 { x: left, y: top },
            Float2 { x: right, y: top },
            Float2 { x: left, y: bottom },
            Float2 { x: right, y: bottom },
        ];
        self.DrawInner(anm, vm, pos)
    }

    /// Rotation around z. Draw3D (x and y rotation) is not ported yet.
    pub fn Draw2D(&self, anm: &AnmLoaded, vm: &AnmVm) -> Option<AnmQuad> {
        if vm.rotation.z == 0.0 {
            return self.DrawNoRotation(anm, vm);
        }
        if !vm.visible || !vm.flag1 || vm.color1.Get(COLOR_A) == 0 {
            return None;
        }
        let (sine, cosine) = vm.rotation.z.sin_cos();
        let x = vm.spriteSize.x * vm.scale.x / 2.0;
        let y = vm.spriteSize.y * vm.scale.y / 2.0;
        let shiftX = if vm.anchor & 1 != 0 { x } else { 0.0 };
        let shiftY = if vm.anchor & 2 != 0 { y } else { 0.0 };
        let pos = [(-x, -y), (x, -y), (-x, y), (x, y)].map(|(cx, cy)| Float2 {
            x: cx * cosine - cy * sine + vm.pos.x + shiftX,
            y: cx * sine + cy * cosine + vm.pos.y + shiftY,
        });
        self.DrawInner(anm, vm, pos)
    }

    fn DrawInner(&self, anm: &AnmLoaded, vm: &AnmVm, pos: [Float2; 4]) -> Option<AnmQuad> {
        let sprite = anm.sprites.get(vm.loadedSprite?)?;
        let u0 = sprite.uvStart.x + vm.uvScrollPos.x;
        let u1 = sprite.uvEnd.x + vm.uvScrollPos.x;
        let v0 = sprite.uvStart.y + vm.uvScrollPos.y;
        let v1 = sprite.uvEnd.y + vm.uvScrollPos.y;
        Some(AnmQuad {
            pos,
            textureUV: [
                Float2 { x: u0, y: v0 },
                Float2 { x: u1, y: v0 },
                Float2 { x: u0, y: v1 },
                Float2 { x: u1, y: v1 },
            ],
            diffuse: if vm.flag17 { vm.color2 } else { vm.color1 },
            blendMode: vm.blendMode,
            texture: sprite.texture,
        })
    }
}

fn WrapUv(value: f32) -> f32 {
    if value >= 1.0 {
        value - 1.0
    } else if value < 0.0 {
        value + 1.0
    } else {
        value
    }
}

/// Gives the wrapping operations the same `Option` shape as checked_div.
trait WrappingSome: Sized {
    fn wrapping_add_some(self, other: Self) -> Option<Self>;
    fn wrapping_sub_some(self, other: Self) -> Option<Self>;
    fn wrapping_mul_some(self, other: Self) -> Option<Self>;
}

impl WrappingSome for i32 {
    fn wrapping_add_some(self, other: i32) -> Option<i32> {
        Some(self.wrapping_add(other))
    }
    fn wrapping_sub_some(self, other: i32) -> Option<i32> {
        Some(self.wrapping_sub(other))
    }
    fn wrapping_mul_some(self, other: i32) -> Option<i32> {
        Some(self.wrapping_mul(other))
    }
}
