//! Version 1 drawing data. The renderer packs these records at compile time.
//! The order of the drawings is part of the genome layout.

use drawing::Animal;
pub(crate) use storage::ANIMALS;
mod apes;
mod birds_a;
mod birds_b;
pub(crate) mod drawing;
mod first_seven;
mod heavy;
mod hoofed_broad;
mod hoofed_long;
mod long_muzzle;
mod round_head;
mod scaled;
mod short_muzzle;
mod small_teeth;
pub(crate) mod storage;

// The index selects a species in version 1. A later version must use its own list.
const DRAWINGS: [&Animal; 55] = [
    &first_seven::FOX,
    &first_seven::BEAR,
    &first_seven::HARE,
    &first_seven::OWL,
    &first_seven::CAT,
    &first_seven::FROG,
    &first_seven::DEER,
    &birds_a::SONGBIRD,
    &apes::MONKEY,
    &apes::GORILLA,
    &apes::LEMUR,
    &apes::SLOTH,
    &birds_a::EAGLE,
    &birds_a::PARROT,
    &birds_a::PENGUIN,
    &birds_a::ROOSTER,
    &birds_a::RAVEN,
    &birds_b::HORNBILL,
    &birds_b::DUCK,
    &birds_b::FLAMINGO,
    &birds_b::OSTRICH,
    &heavy::ELEPHANT,
    &heavy::RHINO,
    &heavy::HIPPO,
    &heavy::WARTHOG,
    &heavy::PIG,
    &hoofed_broad::COW,
    &hoofed_broad::BUFFALO,
    &hoofed_broad::GOAT,
    &hoofed_broad::RAM,
    &hoofed_long::KUDU,
    &hoofed_long::GIRAFFE,
    &hoofed_long::ZEBRA,
    &hoofed_long::HORSE,
    &hoofed_long::LLAMA,
    &long_muzzle::WOLF,
    &long_muzzle::FENNEC,
    &long_muzzle::HOUND,
    &round_head::PANDA,
    &round_head::REDPANDA,
    &round_head::KOALA,
    &round_head::RACCOON,
    &round_head::OTTER,
    &scaled::TURTLE,
    &scaled::CROCODILE,
    &scaled::CHAMELEON,
    &short_muzzle::LION,
    &short_muzzle::TIGER,
    &short_muzzle::LEOPARD,
    &short_muzzle::LYNX,
    &small_teeth::MOUSE,
    &small_teeth::SQUIRREL,
    &small_teeth::BEAVER,
    &small_teeth::HEDGEHOG,
    &small_teeth::MEERKAT,
];

pub(crate) fn name(index: usize) -> &'static str {
    const NAMES: [&str; DRAWINGS.len()] = {
        let mut names = [""; DRAWINGS.len()];
        let mut i = 0;
        while i < DRAWINGS.len() {
            names[i] = DRAWINGS[i].name;
            i += 1;
        }
        names
    };
    NAMES[index]
}
