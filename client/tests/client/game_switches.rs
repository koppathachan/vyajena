//! no-games: each game has its own switch, fast (no server): the rule between
//! the switches and the three settings a `Profile` carries.

use client::engine::step::switches::{GameSettings, GameSwitch};

const NEVER_TOUCHED: GameSettings = GameSettings {
    games_off: false,
    pipopipette_off: false,
    vyrds_on: false,
};

// spec: no-games/a-user-can-turn-games-off
#[test]
fn pipopipette_starts_on_and_vyrds_starts_off() {
    let carol = GameSettings::from_profile(None, None, None);
    assert_eq!(carol, NEVER_TOUCHED);
    assert!(carol.plays(GameSwitch::Pipopipette));
    assert!(!carol.plays(GameSwitch::Vyrds));
    assert!(carol.in_game_groups());
}

// spec: no-games/each-game-has-its-own-switch
#[test]
fn each_pair_of_switches_gives_its_three_settings() {
    let pairs = [
        (true, false, NEVER_TOUCHED),
        (
            true,
            true,
            GameSettings {
                games_off: false,
                pipopipette_off: false,
                vyrds_on: true,
            },
        ),
        (
            false,
            true,
            GameSettings {
                games_off: false,
                pipopipette_off: true,
                vyrds_on: true,
            },
        ),
        (
            false,
            false,
            GameSettings {
                games_off: true,
                pipopipette_off: true,
                vyrds_on: false,
            },
        ),
    ];
    for (pipopipette, vyrds, expected) in pairs {
        let by_pipopipette_last = NEVER_TOUCHED
            .with(GameSwitch::Vyrds, vyrds)
            .with(GameSwitch::Pipopipette, pipopipette);
        let by_vyrds_last = NEVER_TOUCHED
            .with(GameSwitch::Pipopipette, pipopipette)
            .with(GameSwitch::Vyrds, vyrds);
        assert_eq!(by_pipopipette_last, expected, "{pipopipette} {vyrds}");
        assert_eq!(by_vyrds_last, expected, "{pipopipette} {vyrds}");
        assert_eq!(expected.plays(GameSwitch::Pipopipette), pipopipette);
        assert_eq!(expected.plays(GameSwitch::Vyrds), vyrds);
        assert_eq!(expected.in_game_groups(), pipopipette || vyrds);
    }
}

// spec: no-games/each-game-has-its-own-switch
#[test]
fn a_switch_changes_its_game_only() {
    let both = NEVER_TOUCHED.with(GameSwitch::Vyrds, true);
    let pipopipette_off = both.with(GameSwitch::Pipopipette, false);
    assert!(pipopipette_off.plays(GameSwitch::Vyrds));
    assert!(!pipopipette_off.games_off, "Vyrds keeps her in game groups");
    assert!(pipopipette_off.pipopipette_off);

    let vyrds_off = both.with(GameSwitch::Vyrds, false);
    assert!(vyrds_off.plays(GameSwitch::Pipopipette));
    assert_eq!(vyrds_off, NEVER_TOUCHED);
}

// spec: no-games/a-user-can-turn-games-off
#[test]
fn the_last_game_off_sets_games_off_and_any_game_on_clears_it() {
    let all_off = NEVER_TOUCHED.with(GameSwitch::Pipopipette, false);
    assert!(all_off.games_off);
    assert!(!all_off.in_game_groups());

    let vyrds_only = all_off.with(GameSwitch::Vyrds, true);
    assert!(!vyrds_only.games_off);
    assert!(!vyrds_only.plays(GameSwitch::Pipopipette));

    let pipopipette_only = all_off.with(GameSwitch::Pipopipette, true);
    assert_eq!(pipopipette_only, NEVER_TOUCHED);
}

// spec: no-games/each-game-has-its-own-switch
#[test]
fn games_off_from_an_older_app_turns_every_game_off() {
    let before_this_change = GameSettings::from_profile(Some(true), None, None);
    assert!(!before_this_change.plays(GameSwitch::Pipopipette));
    assert!(!before_this_change.plays(GameSwitch::Vyrds));

    let with_vyrds_stored = GameSettings::from_profile(Some(true), None, Some(true));
    assert!(!with_vyrds_stored.plays(GameSwitch::Vyrds));

    let vyrds_on = before_this_change.with(GameSwitch::Vyrds, true);
    assert!(vyrds_on.plays(GameSwitch::Vyrds));
    assert!(
        !vyrds_on.plays(GameSwitch::Pipopipette),
        "turning Vyrds on does not turn Pipopipette back on"
    );
}
