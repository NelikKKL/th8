//! Operand resolution (EclOperandsInt.cpp and EclOperandsFloat.cpp).

use crate::th08::Globals;
use crate::EclManager::EclRawInstruction;
use crate::EnemyManager::Enemy;
use crate::Float3::Float3;

enum Value {
    Int(i32),
    Float(f32),
}

impl Globals {
    /// Reading side shared by ResolveInt and ResolveFloat.
    fn ResolveVariable(&mut self, enemy: &Enemy, id: i32, isFloat: bool) -> Option<Value> {
        use Value::{Float, Int};
        let context = &enemy.activeEclContext;
        Some(match id {
            10000..=10007 => Int(context.intVariables[(id - 10000) as usize]),
            10008..=10015 => Int(enemy.eclIntVariables[(id - 10008) as usize]),
            10016..=10023 => Float(context.floatVariables[(id - 10016) as usize]),
            10024..=10031 => Float(enemy.eclFloatVariables[(id - 10024) as usize]),
            10032 => Int((self.anmManager.rng.GetRandomU32() & 0x7fff_ffff) as i32),
            10033 => Float(self.anmManager.rng.GetRandomF32()),
            10034 => Int(self.anmManager.rng.GetRandomU32() as i32),
            10035 => Float(self.anmManager.rng.GetRandomF32Signed()),
            10036..=10039 => Int(context.extraIntVariables[(id - 10036) as usize]),
            10040 => Int(self.gameManager.difficulty),
            10041 => Int(self.gameManager.rank),
            10042 => Float(enemy.worldPosition.x),
            10043 => Float(enemy.worldPosition.y),
            10044 => Float(enemy.worldPosition.z),
            10045 => Float(self.player.position.x),
            10046 => Float(self.player.position.y),
            10047 => Float(self.player.position.z),
            10048 => Float(self.player.AngleToPoint(&enemy.worldPosition)),
            10049 => Int(enemy.bossTimer.current),
            10050 => {
                let delta: Float3 = self.player.position - enemy.worldPosition;
                Float((delta.x * delta.x + delta.y * delta.y + delta.z * delta.z).sqrt())
            }
            10051 => Int(enemy.life),
            10052 => Int(self.gameManager.shotType),
            10053..=10056 => Int(context.callParameterInts[(id - 10053) as usize]),
            10057..=10060 => Float(context.callParameterFloats[(id - 10057) as usize]),
            10061..=10064 => Int(self.callParameters.ints[(id - 10061) as usize]),
            10065..=10068 => Float(self.callParameters.floats[(id - 10065) as usize]),
            10069 => Float(enemy.movementAngle),
            10070 => Float(enemy.angularVelocity),
            10071 => Float(enemy.speed),
            10072 => Float(enemy.acceleration),
            10073 => Float(enemy.orbitRadius),
            10074 => Float(enemy.movementInterpolationOrigin.x),
            10075 => Float(enemy.movementInterpolationOrigin.y),
            10076 => Float(enemy.movementInterpolationOrigin.z),
            10077 => Float(enemy.orbitAngle),
            10078 => Float(enemy.orbitAngularVelocity),
            10079 if isFloat => Float(enemy.movementInterpolationDelta.x),
            10080 if isFloat => Float(enemy.movementInterpolationDelta.y),
            10081 if isFloat => Float(enemy.movementInterpolationDelta.z),
            10082 if isFloat => Float(self.anmManager.rng.GetRandomF32InRange(6.2831855) - 3.1415927),
            10083 => Int(enemy.lastDamage),
            10084 => Int(i32::from(enemy.bossSlot)),
            10085 => Float(enemy.lastFrameDisplacement.x),
            10086 => Float(enemy.lastFrameDisplacement.y),
            10087 => Float(enemy.lastFrameDisplacement.z),
            10088..=10091 => Int(enemy.lifeCallbackThresholds[(id - 10088) as usize]),
            10092 => Int(enemy.itemDropType),
            10093 => Int(enemy.score),
            10094 => Float(context.extraFloatVariables[0]),
            10095 => Float(context.extraFloatVariables[1]),
            10096 => Int(self.ParentChainDepth(enemy)),
            10097 => Int(i32::from(self.player.IsYoukai())),
            // Time orbs and spell capture are not ported: report "no".
            10098 | 10099 => Int(0),
            10100 if !isFloat => Int(0),
            _ => return None,
        })
    }

    pub fn ResolveInt(&mut self, enemy: &Enemy, operand: i32) -> i32 {
        match self.ResolveVariable(enemy, operand, false) {
            Some(Value::Int(value)) => value,
            Some(Value::Float(value)) => value as i32,
            None => operand,
        }
    }

    pub fn ResolveFloat(&mut self, enemy: &Enemy, operand: f32) -> f32 {
        match self.ResolveVariable(enemy, operand as i32, true) {
            Some(Value::Int(value)) => value as f32,
            Some(Value::Float(value)) => value,
            None => operand,
        }
    }

    pub fn IntVariableMut<'a>(&'a mut self, enemy: &'a mut Enemy, id: i32) -> Option<&'a mut i32> {
        Some(match id {
            10000..=10007 => &mut enemy.activeEclContext.intVariables[(id - 10000) as usize],
            10008..=10015 => &mut enemy.eclIntVariables[(id - 10008) as usize],
            10036..=10039 => &mut enemy.activeEclContext.extraIntVariables[(id - 10036) as usize],
            10040 => &mut self.gameManager.difficulty,
            10041 => &mut self.gameManager.rank,
            10049 => &mut enemy.bossTimer.current,
            10051 => &mut enemy.life,
            10053..=10056 => &mut enemy.activeEclContext.callParameterInts[(id - 10053) as usize],
            10061..=10064 => &mut self.callParameters.ints[(id - 10061) as usize],
            10092 => &mut enemy.itemDropType,
            10093 => &mut enemy.score,
            _ => return None,
        })
    }

    pub fn FloatVariableMut<'a>(&'a mut self, enemy: &'a mut Enemy, id: i32) -> Option<&'a mut f32> {
        Some(match id {
            10016..=10023 => &mut enemy.activeEclContext.floatVariables[(id - 10016) as usize],
            10024..=10031 => &mut enemy.eclFloatVariables[(id - 10024) as usize],
            10042 => &mut enemy.position.x,
            10043 => &mut enemy.position.y,
            10044 => &mut enemy.position.z,
            10045 => &mut self.player.position.x,
            10046 => &mut self.player.position.y,
            10047 => &mut self.player.position.z,
            10057..=10060 => &mut enemy.activeEclContext.callParameterFloats[(id - 10057) as usize],
            10065..=10068 => &mut self.callParameters.floats[(id - 10065) as usize],
            10069 => &mut enemy.movementAngle,
            10070 => &mut enemy.angularVelocity,
            10071 => &mut enemy.speed,
            10072 => &mut enemy.acceleration,
            10073 => &mut enemy.orbitRadius,
            10074 => &mut enemy.movementInterpolationOrigin.x,
            10075 => &mut enemy.movementInterpolationOrigin.y,
            10076 => &mut enemy.movementInterpolationOrigin.z,
            10077 => &mut enemy.orbitAngle,
            10078 => &mut enemy.orbitAngularVelocity,
            10079 => &mut enemy.movementInterpolationDelta.x,
            10080 => &mut enemy.movementInterpolationDelta.y,
            10081 => &mut enemy.movementInterpolationDelta.z,
            10094 => &mut enemy.activeEclContext.extraFloatVariables[0],
            10095 => &mut enemy.activeEclContext.extraFloatVariables[1],
            _ => return None,
        })
    }

    /// Integer operand, resolved if its flag bit is set.
    pub fn ReadInt(&mut self, enemy: &Enemy, instruction: &EclRawInstruction, index: usize) -> i32 {
        let raw = self.eclManager.ReadInt(instruction.Operand(index));
        if instruction.IsVar(index) {
            self.ResolveInt(enemy, raw)
        } else {
            raw
        }
    }

    pub fn ReadFloat(&mut self, enemy: &Enemy, instruction: &EclRawInstruction, index: usize) -> f32 {
        let raw = self.eclManager.ReadFloat(instruction.Operand(index));
        if instruction.IsVar(index) {
            self.ResolveFloat(enemy, raw)
        } else {
            raw
        }
    }

    /// `*WriteInt(index)`: the current value behind the l-value.
    pub fn PeekInt(&mut self, enemy: &mut Enemy, instruction: &EclRawInstruction, index: usize) -> i32 {
        let raw = self.eclManager.ReadInt(instruction.Operand(index));
        if instruction.IsVar(index) {
            if let Some(variable) = self.IntVariableMut(enemy, raw) {
                return *variable;
            }
        }
        raw
    }

    pub fn WriteInt(&mut self, enemy: &mut Enemy, instruction: &EclRawInstruction, index: usize, value: i32) {
        let offset = instruction.Operand(index);
        let raw = self.eclManager.ReadInt(offset);
        if instruction.IsVar(index) {
            if let Some(variable) = self.IntVariableMut(enemy, raw) {
                *variable = value;
                return;
            }
        }
        self.eclManager.Write(offset, value.to_le_bytes());
    }

    pub fn PeekFloat(&mut self, enemy: &mut Enemy, instruction: &EclRawInstruction, index: usize) -> f32 {
        let raw = self.eclManager.ReadFloat(instruction.Operand(index));
        if instruction.IsVar(index) {
            if let Some(variable) = self.FloatVariableMut(enemy, raw as i32) {
                return *variable;
            }
        }
        raw
    }

    pub fn WriteFloat(&mut self, enemy: &mut Enemy, instruction: &EclRawInstruction, index: usize, value: f32) {
        let offset = instruction.Operand(index);
        let raw = self.eclManager.ReadFloat(offset);
        if instruction.IsVar(index) {
            if let Some(variable) = self.FloatVariableMut(enemy, raw as i32) {
                *variable = value;
                return;
            }
        }
        self.eclManager.Write(offset, value.to_le_bytes());
    }
}
