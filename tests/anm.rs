//! ANM interpreter checks on a hand-built file. No game data.
#![allow(non_snake_case)]

use th08::AnmManager::{AnmManager, AnmVm, CreateTextureFromAnm};

fn u32s(out: &mut Vec<u8>, values: &[u32]) {
    values.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn instruction(out: &mut Vec<u8>, opcode: i16, args: &[u32]) {
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(8 + 4 * args.len() as u16).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    u32s(out, args);
}

fn build() -> Vec<u8> {
    let (spriteAt, textureAt, scriptAt) = (0x4cu32, 0x60u32, 0x80u32);
    let mut file = Vec::new();
    // AnmRawEntry: 1 sprite, 1 script, 2x2, version 3, hasData.
    u32s(&mut file, &[1, 1, 0, 2, 2, 1, 0, 0, 0, 0, 3, 0, textureAt, 1, 0, 0]);
    u32s(&mut file, &[spriteAt, 0, scriptAt]);
    u32s(&mut file, &[0, 0f32.to_bits(), 0f32.to_bits(), 2f32.to_bits(), 2f32.to_bits()]);
    file.extend_from_slice(b"THTX");
    for v in [0u16, 1, 2, 2, 0, 0] {
        file.extend_from_slice(&v.to_le_bytes());
    }
    file.extend_from_slice(&[10, 20, 30, 40].repeat(4));
    assert_eq!(file.len(), scriptAt as usize);
    instruction(&mut file, 3, &[0]); // Sprite
    instruction(&mut file, 17, &[10f32.to_bits(), 0, 0, 10]); // PosTimeLinear
    instruction(&mut file, 20, &[]); // Stop
    instruction(&mut file, 21, &[1]); // InterruptLabel 1
    instruction(&mut file, 8, &[0]); // Alpha 0
    instruction(&mut file, 20, &[]);
    instruction(&mut file, -1, &[]);
    file
}

#[test]
fn script_moves_draws_and_takes_an_interrupt() {
    let mut manager = AnmManager::default();
    let mut anm = manager.LoadAnm(build()).expect("load");
    assert_eq!(anm.textures[0].rgba[..4], [30, 20, 10, 40]);

    let mut vm = AnmVm::default();
    assert!(manager.ExecuteAnmIdx(&mut anm, &mut vm, 0));
    assert_eq!(vm.pos.x, 1.0);
    for _ in 0..20 {
        assert!(!manager.ExecuteScript(&mut anm, &mut vm));
    }
    assert_eq!(vm.pos.x, 10.0);

    let quad = manager.Draw2D(&anm, &vm).expect("visible");
    assert_eq!((quad.pos[0].x, quad.pos[3].x, quad.textureUV[3].x), (9.0, 11.0, 1.0));

    vm.pendingInterrupt = 1;
    manager.ExecuteScript(&mut anm, &mut vm);
    assert_eq!(vm.color1.a(), 0);
    assert!(manager.Draw2D(&anm, &vm).is_none());
}

#[test]
fn decodes_16_bit_textures() {
    let pixel = |format, value: u16| CreateTextureFromAnm(1, 1, format, &value.to_le_bytes()).unwrap().rgba;
    assert_eq!(pixel(2, 0xfc00), [255, 0, 0, 255]);
    assert_eq!(pixel(3, 0x07e0), [0, 255, 0, 255]);
    assert_eq!(pixel(5, 0xf00f), [0, 0, 255, 255]);
}

#[test]
fn rejects_truncated_files() {
    let manager = AnmManager::default();
    let file = build();
    assert!(manager.LoadAnm(file[..0x70].to_vec()).is_none());
    assert!(manager.LoadAnm(Vec::new()).is_none());
}
