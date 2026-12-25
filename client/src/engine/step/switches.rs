//! no-games: Each game has its own switch (change `vyrds-games`). The pure
//! rule between a user's switches and the three settings their `Profile`
//! carries, and what each setting decides.

/// A game a user can turn on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSwitch {
    /// Pipopipette: on until the user turns it off.
    Pipopipette,
    /// Vyrds: off until the user turns it on.
    Vyrds,
}

/// A user's game settings as their `Profile` carries them; an absent field is
/// false.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameSettings {
    /// `Profile.games_off`: true only while every game is off. The only
    /// setting that decides membership of hidden game groups.
    pub games_off: bool,
    /// `Profile.pipopipette_off`: the user does not play Pipopipette.
    pub pipopipette_off: bool,
    /// `Profile.vyrds_on`: the user plays Vyrds.
    pub vyrds_on: bool,
}

impl GameSettings {
    /// The settings a stored profile holds.
    pub fn from_profile(
        games_off: Option<bool>,
        pipopipette_off: Option<bool>,
        vyrds_on: Option<bool>,
    ) -> Self {
        Self {
            games_off: games_off.unwrap_or(false),
            pipopipette_off: pipopipette_off.unwrap_or(false),
            vyrds_on: vyrds_on.unwrap_or(false),
        }
    }

    /// Whether the user plays `game`: its own setting says so and games are
    /// not off altogether.
    pub fn plays(self, game: GameSwitch) -> bool {
        if self.games_off {
            return false;
        }
        match game {
            GameSwitch::Pipopipette => !self.pipopipette_off,
            GameSwitch::Vyrds => self.vyrds_on,
        }
    }

    /// The settings after the user turns `game` on or off. That switch changes
    /// that game only; `games_off` is true exactly while every game is off.
    pub fn with(self, game: GameSwitch, on: bool) -> Self {
        let pipopipette = match game {
            GameSwitch::Pipopipette => on,
            GameSwitch::Vyrds => self.plays(GameSwitch::Pipopipette),
        };
        let vyrds = match game {
            GameSwitch::Vyrds => on,
            GameSwitch::Pipopipette => self.plays(GameSwitch::Vyrds),
        };
        Self {
            games_off: !pipopipette && !vyrds,
            pipopipette_off: !pipopipette,
            vyrds_on: vyrds,
        }
    }

    /// Whether the user belongs in hidden game groups: while at least one game
    /// is on (hidden-game-groups: The games switch is the only consent).
    pub fn in_game_groups(self) -> bool {
        !self.games_off
    }
}
