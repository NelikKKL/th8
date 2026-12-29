//! ECL, timeline, enemy and bullet checks on a hand-built script. No game data.
#![allow(non_snake_case)]

use th08::th08::{DrawList, Globals};
use th08::Float3::Float3;

const I0: u32 = 10000;
const I1: u32 = 10001;
const I2: u32 = 10002;
const I3: u32 = 10003;
const ENEMY_F0: f32 = 10024.0;

fn u32s(out: &mut Vec<u8>, values: &[u32]) {
    values.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn instruction(out: &mut Vec<u8>, time: i32, opcode: i16, difficulty: u8, flags: u16, args: &[u32]) {
    u32s(out, &[time as u32]);
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(12 + 4 * args.len() as u16).to_le_bytes());
    out.extend_from_slice(&[0, difficulty]);
    out.extend_from_slice(&flags.to_le_bytes());
    u32s(out, args);
}

fn build() -> Vec<u8> {
    let mut main = Vec::new();
    instruction(&mut main, 0, 6, 0xff, 0b001, &[I0, 3]); // I0 = 3
    instruction(&mut main, 0, 20, 0xff, 0b011, &[I0, I0, 4]); // I0 = I0 + 4
    instruction(&mut main, 0, 6, 0x01, 0b001, &[I3, 9]); // Easy only
    instruction(&mut main, 0, 6, 0xff, 0b001, &[I1, 0]);
    instruction(&mut main, 0, 6, 0xff, 0b001, &[I2, 5]);
    instruction(&mut main, 0, 20, 0xff, 0b011, &[I1, I1, 1]); // loop body
    instruction(&mut main, 0, 5, 0xff, 0b100, &[0, -24i32 as u32, I2]);
    instruction(&mut main, 0, 52, 0xff, 0, &[1]); // CALL sub 1
    let speed = 2f32.to_bits();
    instruction(&mut main, 0, 99, 0xff, 0, &[0, 8, 1, speed, speed, 0, 0, 0]); // circle
    instruction(&mut main, 10000, 0, 0xff, 0, &[]);

    let mut child = Vec::new();
    instruction(&mut child, 0, 7, 0xff, 0b001, &[ENEMY_F0.to_bits(), 1.5f32.to_bits()]);
    instruction(&mut child, 0, 53, 0xff, 0, &[]); // RETURN

    let timelineAt = 0x50u32;
    let mainAt = timelineAt + 32 + 8;
    let childAt = mainAt + main.len() as u32;

    let mut file = Vec::new();
    u32s(&mut file, &[0x800]);
    file.extend_from_slice(&2i16.to_le_bytes());
    file.extend_from_slice(&1i16.to_le_bytes());
    let mut timelines = [0u32; 16];
    timelines[0] = timelineAt;
    u32s(&mut file, &timelines);
    u32s(&mut file, &[mainAt, childAt]);
    assert_eq!(file.len(), timelineAt as usize);

    // Timeline: spawn sub 0 at (192, 100) with 40 life. At frame 100, after the
    // bullet cancel field of the player's entrance is gone.
    u32s(&mut file, &[100]);
    file.extend_from_slice(&0i16.to_le_bytes());
    file.extend_from_slice(&[32, 0xff]);
    u32s(&mut file, &[0, 192f32.to_bits(), 100f32.to_bits(), 40, -1i32 as u32, 100]);
    u32s(&mut file, &[-1i32 as u32]);
    file.extend_from_slice(&[0, 0, 8, 0]);

    file.extend(main);
    file.extend(child);
    file
}

fn start() -> Globals {
    let mut globals = Globals::new(0x1234, 1);
    assert!(globals.eclManager.Load(build()));
    // There is no .sht file here, so give the player a hitbox.
    globals.player.hurtboxHalfSize = Float3::new(1.5, 1.5, 5.0);
    globals
}

/// Runs up to and including the frame that spawns the enemy.
fn spawn(globals: &mut Globals) {
    for _ in 0..101 {
        globals.Frame(0);
    }
}

#[test]
fn script_spawns_an_enemy_that_shoots_a_circle() {
    let mut globals = start();
    spawn(&mut globals);

    let enemy = globals.enemyManager.enemies[0].as_ref().expect("enemy");
    assert_eq!(enemy.life, 40);
    assert_eq!(enemy.activeEclContext.intVariables[..4], [7, 5, 0, 0]);
    assert_eq!(enemy.eclFloatVariables[0], 1.5);
    assert_eq!(globals.bulletManager.activeBulletCount, 8);

    let mut list = DrawList::default();
    globals.Draw(&mut list);
    assert_eq!(list.vertices.len() % 48, 0);
}

#[test]
fn bullets_hit_once_and_leave_the_screen() {
    let mut globals = start();
    spawn(&mut globals);
    for _ in 0..300 {
        globals.Frame(0);
    }
    assert_eq!(globals.bulletManager.activeBulletCount, 0);
    // One bullet of the ring flies straight down into the player.
    assert_eq!(globals.player.hits, 1);
    assert_eq!(globals.gameManager.livesRemaining, 1);
}

#[test]
fn power_items_are_collected() {
    let mut globals = Globals::new(1, 1);
    globals.player.itemCollectionHalfSize = Float3::new(12.0, 12.0, 5.0);
    globals.Frame(0);
    let position = globals.player.position;
    globals.SpawnItem(position, 0, 0);
    globals.Frame(0);
    assert_eq!(globals.gameManager.power, 1);
    assert!(globals.itemManager.itemList.is_empty());
}

#[test]
fn truncated_script_is_rejected() {
    let mut globals = Globals::new(0, 1);
    assert!(!globals.eclManager.Load(vec![0, 8, 0, 0, 9, 0, 0, 0]));
}
