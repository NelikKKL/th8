//! Dialogue interpreter and stage order, on a hand-built message file.
#![allow(non_snake_case)]

use th08::th08::Globals;

fn instruction(out: &mut Vec<u8>, opcode: u8, args: &[u8]) {
    out.extend_from_slice(&[0, 0, opcode, args.len() as u8]);
    out.extend_from_slice(args);
}

fn message_file() -> Vec<u8> {
    let mut file = Vec::new();
    file.extend_from_slice(&1i32.to_le_bytes());
    file.extend_from_slice(&8i32.to_le_bytes());
    // Speaker text is stored XOR 0x77, including the terminator.
    instruction(&mut file, 16, &[b'H' ^ 0x77, b'i' ^ 0x77, 0x77]);
    instruction(&mut file, 4, &10i32.to_le_bytes());
    instruction(&mut file, 0, &[]);
    file
}

#[test]
fn dialogue_shows_text_waits_and_ends() {
    let mut globals = Globals::new(1, 1);
    assert!(!globals.gui.IsDialoguePresent());
    globals.gui.LoadMsg(message_file());
    globals.MsgRead(0);
    assert!(globals.gui.MsgWait());

    globals.Frame(0);
    assert!(globals.Gui_Text().iter().any(|line| line.text == b"Hi"));

    for _ in 0..12 {
        globals.Frame(0);
    }
    assert!(!globals.gui.IsDialoguePresent());
    assert!(!globals.gui.MsgWait());
}

#[test]
fn unknown_message_is_ignored() {
    let mut globals = Globals::new(1, 1);
    globals.gui.LoadMsg(message_file());
    globals.MsgRead(5);
    assert!(!globals.gui.IsDialoguePresent());
}

#[test]
fn stage_order_depends_on_team_and_route() {
    let mut globals = Globals::new(1, 1);
    let mut next = |stage: usize, shotType: i32, route: i32| {
        globals.currentStage = stage;
        globals.gameManager.shotType = shotType;
        globals.gameManager.finalStageRoute = route;
        globals.NextStageIndex()
    };
    assert_eq!(next(0, 0, 0), Some(1));
    assert_eq!(next(2, 0, 0), Some(4));
    assert_eq!(next(2, 1, 0), Some(3));
    assert_eq!(next(5, 0, 0), Some(6));
    assert_eq!(next(5, 0, 1), Some(7));
    assert_eq!(next(6, 0, 0), None);
}
