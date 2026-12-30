//! Runs every bomb to its end without game files, to catch panics in the bomb
//! code (debug builds also check arithmetic overflow).
#![allow(non_snake_case)]

use th08::th08::{DrawList, Globals};
use th08::Player::{PLAYER_STATE_DYING, TH_BUTTON_BOMB, TH_BUTTON_FOCUS};

#[test]
fn every_bomb_starts_and_ends() {
    for shotType in 0..12 {
        for focus in [0, TH_BUTTON_FOCUS] {
            for lastSpell in [false, true] {
                let case = format!("shot {shotType}, focus {focus}, last spell {lastSpell}");
                let mut globals = Globals::new(1, 1);
                globals.gameManager.shotType = shotType;
                globals.gameManager.SetYoukaiGaugeLimits();
                globals.player.Initialize(shotType);
                globals.Frame(focus);

                globals.gameManager.bombsRemaining = 1;
                globals.player.deathbombWindowFrames = 8;
                if lastSpell {
                    globals.player.playerState = PLAYER_STATE_DYING;
                    globals.player.deathbombPending = true;
                }
                globals.Frame(focus | TH_BUTTON_BOMB);
                assert!(globals.player.bombState.isInUse, "{case}");
                assert_eq!(globals.gameManager.bombsRemaining, 0, "{case}");

                let mut list = DrawList::default();
                for _ in 0..400 {
                    globals.Frame(focus);
                    globals.Draw(&mut list);
                }
                assert!(!globals.player.bombState.isInUse, "{case}");
            }
        }
    }
}
