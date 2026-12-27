use avatar_svg::wild::GENOME_LEN;

use crate::tone::{Scale, Tone};

macro_rules! regions {
    ($($name:ident: $start:literal, $len:literal;)+) => {
        $(pub(crate) const $name: usize = $start;)+

        #[test]
        fn reserved_regions_do_not_overlap() {
            let ranges = [$(($name, $len, stringify!($name))),+];
            for pair in ranges.windows(2) {
                let [(start, len, name), (next, _, next_name)] = pair else { unreachable!() };
                assert!(start + len <= *next, "{name} overlaps {next_name}");
            }
            let (start, len, _) = ranges[ranges.len() - 1];
            assert!(start + len <= GENOME_LEN);
        }
    };
}

// Start and reserved length. Do not reuse these bytes in version 1.
// Ears and crests share ear shape, corner and light bytes. Eye ink and its
// disc share the eye outline. Byte 5 of each split picks a corner and light sign.
// Bytes 1400–2047 are free in Folded paper, not reserved for colour.
regions! {
    ANIMAL: 1024, 2;
    KIND: 1026, 1;
    BUILD: 1028, 3;
    BONES: 1032, 8;
    POSTURE: 1044, 8;
    EAR: 1056, 7;
    EAR_IN: 1064, 1;
    EAR_LEFT: 1072, 64;
    EAR_RIGHT: 1136, 64;
    EYE: 1200, 15;
    EYE_OUTLINE: 1216, 16;
    MOUTH: 1248, 4;
    MARK: 1252, 1;
    REGION: 1253, 14;
    RARE: 1272, 4;
    SPLIT: 1280, 42;
    FLIP: 1344, 3;
    GROUP: 1352, 24;
    HEAD: 2048, 128;
    HEAD_RIGHT: 2176, 128;
    PART: 2304, 128;
    PART_RIGHT: 2432, 128;
    OWN: 2560, 64;
    OWN_RIGHT: 2624, 64;
    BODY: 2688, 192;
    BODY_RIGHT: 2880, 192;
    LIGHT_HEAD: 3072, 64;
    LIGHT_PART: 3136, 64;
    LIGHT_BODY: 3200, 64;
    LIGHT_EAR: 3264, 64;
}

pub(crate) const EYE_LID: usize = EYE + 12;
pub(crate) const EYE_SLANT: usize = EYE + 13;
pub(crate) const EYE_WIDTH: usize = EYE + 14;

#[derive(Clone, Copy)]
pub(crate) struct Reader<'a>(pub &'a [u8; GENOME_LEN]);

impl Reader<'_> {
    pub fn u(self, i: usize) -> f64 {
        f64::from(self.0[i]) / 255.0
    }

    pub fn s(self, i: usize) -> f64 {
        self.u(i) * 2.0 - 1.0
    }

    pub fn soft(self, i: usize) -> f64 {
        let t = self.s(i);
        0.55 * t + 0.45 * t * t * t
    }

    pub fn pick(self, i: usize, len: usize) -> usize {
        usize::from(self.0[i]) * len / 256
    }

    pub fn bit(self, i: usize) -> bool {
        self.0[i] >= 128
    }

    pub fn light(self, t: Tone, i: usize) -> Tone {
        let amount = if matches!(t.scale, Scale::Fur | Scale::Mark) {
            0.26
        } else {
            0.16
        };
        shade(t, self.s(i) * amount)
    }
}

pub(crate) fn shade(mut tone: Tone, add: f64) -> Tone {
    let limit = match tone.scale {
        Scale::Ink | Scale::Light => return tone,
        Scale::Fur | Scale::Mark => 4.0,
        _ => 3.0,
    };
    tone.step = (tone.step + add).clamp(0.0, limit);
    tone
}

pub(crate) fn lim([lo, hi]: [f64; 2], t: f64) -> f64 {
    lo + (hi - lo) * t
}
