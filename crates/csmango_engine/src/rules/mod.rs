mod counter_strafe;
mod crosshair_far;
mod died_flashed;
mod no_effect_utility;
mod off_guard;
mod peeks;
mod repeated_death_spot;
mod spray_control;
mod team_flash;
mod untraded_death;
mod unused_utility;
mod whiffed_duel;

pub use peeks::peek_limits;

use crate::rule::Rule;

pub static RULES: &[&dyn Rule] = &[
    &untraded_death::UntradedDeath,
    &team_flash::TeamFlash,
    &no_effect_utility::NoEffectUtility,
    &repeated_death_spot::RepeatedDeathSpot,
    &counter_strafe::CounterStrafe,
    &spray_control::SprayControl,
    &crosshair_far::CrosshairFar,
    &whiffed_duel::WhiffedDuel,
    &died_flashed::DiedFlashed,
    &unused_utility::UnusedUtility,
    &off_guard::OffGuard,
    &peeks::Peeks,
];
