//! One file per rule. `RULES` in `review.rs` lists the order they run in.

mod bad_buy;
mod bomb_clock;
mod counter_strafe;
mod crosshair_far;
mod died_flashed;
mod no_effect_utility;
mod off_guard;
mod repeated_death_spot;
mod spray_control;
mod team_flash;
mod untraded_death;
mod unused_utility;
mod whiffed_duel;

pub(crate) use bad_buy::BadBuy;
pub(crate) use bomb_clock::BombClock;
pub(crate) use counter_strafe::CounterStrafe;
pub(crate) use crosshair_far::CrosshairFar;
pub(crate) use died_flashed::DiedFlashed;
pub(crate) use no_effect_utility::NoEffectUtility;
pub(crate) use off_guard::OffGuard;
pub(crate) use repeated_death_spot::RepeatedDeathSpot;
pub(crate) use spray_control::SprayControl;
pub(crate) use team_flash::TeamFlash;
pub(crate) use untraded_death::UntradedDeath;
pub(crate) use unused_utility::UnusedUtility;
pub(crate) use whiffed_duel::WhiffedDuel;
