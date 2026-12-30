//! ECL file access and the interpreter context (EclManager.cpp/.hpp).
//! Instruction pointers are byte offsets into the file.

use crate::Supervisor::ZunTimer;

pub const MAX_ECL_CALL_DEPTH: usize = 16;

#[derive(Clone, Copy, Default)]
pub struct EclRawInstruction {
    pub offset: usize,
    pub time: i32,
    pub opcode: i16,
    pub nextOffset: i16,
    pub difficultyMask: u8,
    pub operandFlags: u16,
}

impl EclRawInstruction {
    pub fn Operand(&self, index: usize) -> usize {
        self.offset + 12 + index * 4
    }
    pub fn Next(&self) -> usize {
        self.offset.wrapping_add(self.nextOffset as usize)
    }
    pub fn IsVar(&self, index: usize) -> bool {
        index < 16 && self.operandFlags & (1u16 << index) != 0
    }
}

#[derive(Clone, Copy, Default)]
pub struct EnemyEclInterpolationSlot {
    /// `callback != NULL` in the original.
    pub active: bool,
    pub timer: ZunTimer,
    pub duration: i32,
    pub callbackIndex: i32,
    pub easing: i32,
    pub parameters: [f32; 4],
    pub affectedVariable: f32,
}

#[derive(Clone, Copy, Default)]
pub struct EnemyEclContext {
    pub currentInstr: usize,
    pub time: ZunTimer,
    pub intVariables: [i32; 8],
    pub floatVariables: [f32; 8],
    pub extraIntVariables: [i32; 4],
    pub extraFloatVariables: [f32; 2],
    pub callParameterInts: [i32; 4],
    pub callParameterFloats: [f32; 4],
    pub secondaryTime: ZunTimer,
    pub interpolationSlots: [EnemyEclInterpolationSlot; 8],
    pub childContextSlot: i32,
    pub subId: i16,
    /// Index into g_EclExInsn and the offset of the instruction that set it.
    pub perFrameCallback: Option<i32>,
    pub perFrameInstruction: usize,
}

impl EnemyEclContext {
    /// The 0x78 byte block from intVariables to callParameterFloats.
    pub fn CopyVariables(&mut self, from: &EnemyEclContext) {
        self.intVariables = from.intVariables;
        self.floatVariables = from.floatVariables;
        self.extraIntVariables = from.extraIntVariables;
        self.extraFloatVariables = from.extraFloatVariables;
        self.callParameterInts = from.callParameterInts;
        self.callParameterFloats = from.callParameterFloats;
    }
}

#[derive(Clone, Copy, Default)]
pub struct EclCallParameters {
    pub ints: [i32; 4],
    pub floats: [f32; 4],
}

#[derive(Default)]
pub struct EclManager {
    pub data: Vec<u8>,
    pub subTable: Vec<usize>,
    pub timelineOffsets: Vec<usize>,
}

impl EclManager {
    pub fn Load(&mut self, data: Vec<u8>) -> bool {
        self.Unload();
        self.data = data;
        if self.ReadInt(0) != 0x800 {
            self.Unload();
            return false;
        }
        let subCount = (self.ReadU16(4) as i16).max(0) as usize;
        let timelineCount = ((self.ReadU16(6) as i16).max(0) as usize).min(16);
        if 0x48 + subCount * 4 > self.data.len() {
            self.Unload();
            return false;
        }
        for index in 0..timelineCount {
            let offset = self.ReadInt(8 + index * 4) as usize;
            self.timelineOffsets.push(offset);
        }
        for index in 0..subCount {
            let offset = self.ReadInt(0x48 + index * 4) as usize;
            self.subTable.push(offset);
        }
        true
    }

    pub fn Unload(&mut self) {
        self.data.clear();
        self.subTable.clear();
        self.timelineOffsets.clear();
    }

    pub fn CallEclSub(&self, context: &mut EnemyEclContext, subId: i16) {
        if subId < 0 {
            return;
        }
        let Some(&offset) = self.subTable.get(subId as usize) else {
            return;
        };
        context.currentInstr = offset;
        context.time.SetCurrent(0);
        context.secondaryTime.SetCurrent(0);
        context.subId = subId;
    }

    fn Bytes<const N: usize>(&self, offset: usize) -> [u8; N] {
        let mut out = [0; N];
        if let Some(source) = offset.checked_add(N).and_then(|end| self.data.get(offset..end)) {
            out.copy_from_slice(source);
        }
        out
    }

    pub fn ReadByte(&self, offset: usize) -> u8 {
        self.Bytes::<1>(offset)[0]
    }
    pub fn ReadU16(&self, offset: usize) -> u16 {
        u16::from_le_bytes(self.Bytes(offset))
    }
    pub fn ReadInt(&self, offset: usize) -> i32 {
        i32::from_le_bytes(self.Bytes(offset))
    }
    pub fn ReadFloat(&self, offset: usize) -> f32 {
        f32::from_le_bytes(self.Bytes(offset))
    }

    /// Writes into the script itself, as the original does for non-variables.
    pub fn Write(&mut self, offset: usize, value: [u8; 4]) {
        if let Some(target) = offset.checked_add(4).and_then(|end| self.data.get_mut(offset..end)) {
            target.copy_from_slice(&value);
        }
    }

    pub fn Instruction(&self, offset: usize) -> Option<EclRawInstruction> {
        if offset.checked_add(12)? > self.data.len() {
            return None;
        }
        Some(EclRawInstruction {
            offset,
            time: self.ReadInt(offset),
            opcode: self.ReadU16(offset + 4) as i16,
            nextOffset: self.ReadU16(offset + 6) as i16,
            difficultyMask: self.ReadByte(offset + 9),
            operandFlags: self.ReadU16(offset + 10),
        })
    }
}
