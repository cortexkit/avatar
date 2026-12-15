//! What the reference frames of the Wild++ creatures (`wild_plus_frames`),
//! the Pixel critters (`pixel_critters_frames`), the Sprouts
//! (`sprouts_frames`) and the Knitted toys (`knitted_toys_frames`) share.
//! Each type's frames are made as the small robots' in
//! `vectors/robots-3d-frames/` are (see the `frames` module): the same two
//! genomes, moments and sizes, drawn through the stage into a host's
//! texture on lavapipe, Mesa's software Vulkan driver, for a desktop app's
//! Linux tests to compare its own frames with. Each type has a folder, a
//! README and a tolerance of its own, described by a [`FrameSet`].

use std::fs;
use std::path::PathBuf;

use avatar_3d::motion::StatusLoop;
use avatar_3d_stage::wgpu;
use avatar_3d_stage::{Background, CreatureSpec, Event, StageView, WgpuRenderer};
use avatar_small_robots::{Mood, GENOME_LEN};

use crate::frames::{lavapipe, read_png, root, spread, write_png};
use crate::inline_stage;
use crate::texture::{host_device, host_texture, read_texture, DRAWN_AND_READ};

/// The genomes drawn, by their file names in `vectors/wild/` less `.hex`;
/// each is also the creature's key. Both are corpus rows of every type
/// drawn here.
const GENOMES: [&str; 2] = ["wild-port-0005", "wild-port-0031"];

/// The frames' edges in pixels; every frame is square, at scale 1.
const SIZES: [u32; 2] = [192, 320];

// The README counts the frames, each genome at all three moments and both
// sizes, in words: twelve.
const _: () = assert!(GENOMES.len() * 3 * SIZES.len() == 12);

/// The format of the texture each frame is drawn into.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The host's `target_time` of each frame's first render call.
const START: f64 = 100.0;

/// The host's time between the render calls that bring a working frame to
/// its stage time, under the stage's 0.25 s cap on one frame's step.
const STEP: f64 = 0.2;

/// Render calls before the working frame: it is the tenth, at stage time
/// 9 × 0.2 = 1.8 s. The Working loop, started at stage time 0, has faded
/// in by 0.5 s.
const WORKING_CALLS: u32 = 10;

/// A frame drawn elsewhere may have a channel more than this many levels
/// (of 255) from the reference on at most the [`FrameSet`]'s share of its
/// pixels.
const TOLERANCE_LEVELS: u8 = 4;

/// The levels the README's table of measured differences gives a column
/// each.
const TABLE_LEVELS: [u8; 8] = [0, 1, 2, 4, 8, 16, 32, 64];

/// What a frame shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    /// The creature neutral, with no status loop, in the stage's first
    /// frame: stage time 0.
    Neutral,
    /// The creature in the Working mood playing the Working status loop,
    /// both set before the first frame, at stage time 1.8 s.
    Working,
    /// The creature at the set's [`FrameSet::blocked_version`], which draws
    /// the Blocked mood as worried waiting rather than anger, in the Blocked
    /// mood with no status loop, set before the first frame, at stage time
    /// 1.8 s.
    Blocked,
}

impl Moment {
    fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Working => "working",
            Self::Blocked => "blocked",
        }
    }
}

/// One creature type's reference frames: where they are kept, how each
/// creature is stored, the tolerance, and what the README says about them.
pub struct FrameSet {
    /// The creatures in the README's title and first line, such as "Wild++
    /// creatures".
    pub creatures: &'static str,
    /// One of them, as the README names it in its sentences.
    pub creature: &'static str,
    /// The folder under `vectors/` the frames and README are kept in.
    pub folder: &'static str,
    /// The stored type every creature is drawn as.
    pub avatar_type: &'static str,
    /// The stored version every creature is drawn at, but in the `blocked`
    /// frames.
    pub version: u32,
    /// The stored version the `blocked` frames draw every creature at: the
    /// first that draws the Blocked mood as worried waiting rather than
    /// anger.
    pub blocked_version: u32,
    /// The `CreatureSpec` constructor, as the README names it.
    pub spec_name: &'static str,
    /// The same constructor: key, genome and version.
    pub spec: fn(&str, Vec<u8>, u32) -> CreatureSpec,
    /// The most per cent of a frame's pixels drawn elsewhere that may have
    /// a channel more than [`TOLERANCE_LEVELS`] off.
    pub tolerance_percent: f64,
    /// The README's row for the frames drawn on an Apple GPU through
    /// Metal, as `compare_with_this_adapter` prints it.
    pub metal_row: &'static str,
    /// The README's sentence on how the tolerance was chosen from that row.
    pub tolerance_note: &'static str,
    /// The environment variable that, set to 1, lets the mint write.
    pub update_var: &'static str,
    /// The mint's test path in the `gpu` test target.
    pub mint_test: &'static str,
    /// The path of the test that checks the frames on lavapipe.
    pub match_test: &'static str,
}

impl FrameSet {
    /// Every frame: each genome, at each moment, at each size.
    fn shots() -> Vec<(&'static str, Moment, u32)> {
        let mut shots = Vec::new();
        for genome in GENOMES {
            for moment in [Moment::Neutral, Moment::Working, Moment::Blocked] {
                for size in SIZES {
                    shots.push((genome, moment, size));
                }
            }
        }
        shots
    }

    /// Where the frames are kept.
    fn dir(&self) -> PathBuf {
        root().join("vectors").join(self.folder)
    }

    /// A frame's file name.
    fn file_name(genome: &str, moment: Moment, size: u32) -> String {
        format!("{genome}-{}-{size}.png", moment.name())
    }

    /// A reference genome's bytes.
    fn genome_bytes(name: &str) -> Vec<u8> {
        let path = root().join(format!("vectors/wild/{name}.hex"));
        let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let hex = hex.trim();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digits"))
            .collect();
        assert_eq!(bytes.len(), GENOME_LEN, "{name}: a stored genome's length");
        bytes
    }

    /// Draws one frame through a texture stage on `device` and reads it
    /// back: RGBA8, sRGB, premultiplied, rows top first.
    fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        genome: &str,
        moment: Moment,
        size: u32,
    ) -> Vec<u8> {
        let renderer = WgpuRenderer::texture_with_device(
            device.clone(),
            queue.clone(),
            FORMAT,
            Background::Transparent,
        )
        .expect("a format the stage draws into");
        let stage = inline_stage(renderer, size, size);
        let version = match moment {
            Moment::Blocked => self.blocked_version,
            Moment::Neutral | Moment::Working => self.version,
        };
        let row = (self.spec)(genome, Self::genome_bytes(genome), version);
        assert_eq!(row.avatar_type, self.avatar_type, "{}", self.spec_name);
        stage.set_creatures(&[row]);
        stage.set_view(StageView::Stage {
            key: genome.to_owned(),
        });
        match moment {
            Moment::Neutral => {}
            Moment::Working => stage.set_state(genome, Mood::Working, Some(StatusLoop::Working)),
            Moment::Blocked => stage.set_state(genome, Mood::Blocked, None),
        }
        let texture = host_texture(device, FORMAT, (size, size), DRAWN_AND_READ);
        let calls = match moment {
            Moment::Neutral => 1,
            Moment::Working | Moment::Blocked => WORKING_CALLS,
        };
        for i in 0..calls {
            let t = START + f64::from(i) * STEP;
            stage
                .render_to_texture(t, &texture)
                .expect("the frame draws");
            if i == 0 {
                let ready = stage.events().into_iter().any(
                    |e| matches!(e, Event::Ready { ref key, time } if key == genome && time == START),
                );
                assert!(ready, "{genome} is drawn from the first frame");
            }
        }
        read_texture(device, queue, &texture)
    }

    /// The per cent of pixels with a channel more than [`TOLERANCE_LEVELS`]
    /// off.
    fn outside_tolerance(reference: &[u8], drawn: &[u8]) -> f64 {
        spread(reference, drawn, &[TOLERANCE_LEVELS])[0].1
    }

    /// The README, as the mint writes it.
    fn readme(&self, adapter: &wgpu::AdapterInfo) -> String {
        let files: String = Self::shots()
            .into_iter()
            .map(|(genome, moment, size)| {
                format!("- `{}`\n", Self::file_name(genome, moment, size))
            })
            .collect();
        let columns: String = TABLE_LEVELS[1..]
            .iter()
            .map(|n| format!(" {n} |"))
            .collect();
        let rule = "---|".repeat(TABLE_LEVELS.len());
        let zeros = " 0% |".repeat(TABLE_LEVELS.len());
        format!(
            "# {creatures} on lavapipe\n\
             \n\
             Reference frames of two {creatures} drawn by the 3D stage on lavapipe, Mesa's \
             software Vulkan driver, for a host's Linux tests to compare its own frames with:\n\
             \n\
             {files}\
             \n\
             Each is RGBA, 8 bits a channel, sRGB, rows top first, on a transparent background, \
             with its colour **premultiplied** by alpha (`encode(c)·a`), as the stage stores it \
             in a host's texture. PNG readers take PNG colour to be straight, so compare the \
             bytes; do not composite them as a PNG.\n\
             \n\
             ## How each was made\n\
             \n\
             The genome is the wild reference genome of the same name in `vectors/wild/`, drawn \
             as `{avatar_type}` version {version} (`{spec_name}`) under its own name as the key, \
             whatever version its corpus row pins, and the `blocked` frames at version \
             {blocked_version}, which draws the Blocked mood as worried waiting rather than \
             anger. Each frame is drawn by a stage of its own, \
             made with `WgpuRenderer::texture_with_device` for `Rgba8UnormSrgb` over \
             `Background::Transparent` and `Stage::new` at the frame's size, scale 1, with \
             `StageOptions {{ build: BuildMode::Inline, build_threads: 1 }}`, then given \
             `set_creatures` with the one {creature} and `set_view(StageView::Stage {{ key }})` \
             before any render call. The {creature} is drawn from the first frame, through the \
             stage camera a {creature} shown alone starts with.\n\
             \n\
             - `neutral`: one call, `render_to_texture({START:.1}, ..)`, which is stage time 0.\n\
             - `working`: `set_state(key, Mood::Working, Some(StatusLoop::Working))` before any \
             render call, then {WORKING_CALLS} calls at target times {START:.1} + {STEP}·i for \
             i = 0 to {last}; the last, at stage time 1.8 s, is the frame. The loop has faded in \
             by then.\n\
             - `blocked`: `set_state(key, Mood::Blocked, None)` before any render call, then the \
             same {WORKING_CALLS} calls; the last, at stage time 1.8 s, is the frame. The mood \
             has blended in by then.\n\
             \n\
             The texture was then copied out.\n\
             \n\
             Drawn on {name}: driver {driver}, {driver_info}.\n\
             \n\
             ## Tolerance\n\
             \n\
             A frame drawn elsewhere matches one of these when **at most {percent}% of its \
             pixels have any channel more than {levels}/255 off**; every other pixel has no \
             channel more than {levels}/255 off.\n\
             \n\
             Measured on these frames, as the share of a frame's pixels with a channel more than \
             N levels off, worst frame of the twelve:\n\
             \n\
             | Drawn on | N = 0 |{columns}\n\
             |{rule}---|\n\
             | lavapipe again, in another run |{zeros}\n\
             {metal_row}\n\
             \n\
             lavapipe of the same version drew every frame byte for byte the same. \
             {tolerance_note} Another GPU or driver may need more.\n\
             \n\
             ## Minting\n\
             \n\
             The mint draws every frame on lavapipe and writes the frames and this README, so \
             none of them is edited by hand:\n\
             \n\
             \x20   {update_var}=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
             {mint_test} -- --exact --ignored --nocapture\n\
             \n\
             `{match_test}` draws them again offscreen and checks them against the tolerance \
             wherever lavapipe is present, and says it skipped otherwise. It needs a GPU \
             adapter, so it is ignored by default:\n\
             \n\
             \x20   cargo test -p cortexkit-avatar-3d-stage --test gpu {match_test} -- --exact \
             --ignored --nocapture\n",
            creatures = self.creatures,
            creature = self.creature,
            avatar_type = self.avatar_type,
            version = self.version,
            blocked_version = self.blocked_version,
            spec_name = self.spec_name,
            last = WORKING_CALLS - 1,
            name = adapter.name,
            driver = adapter.driver,
            driver_info = adapter.driver_info,
            percent = self.tolerance_percent,
            levels = TOLERANCE_LEVELS,
            metal_row = self.metal_row,
            tolerance_note = self.tolerance_note,
            update_var = self.update_var,
            mint_test = self.mint_test,
            match_test = self.match_test,
        )
    }

    /// Whether `adapter` is the lavapipe the stored frames were drawn on:
    /// the README's "Drawn on" line, which the mint writes, names the same
    /// device, driver and driver version.
    fn drew_the_stored_frames(&self, adapter: &wgpu::AdapterInfo) -> bool {
        let path = self.dir().join("README.md");
        let readme =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let line = format!(
            "Drawn on {}: driver {}, {}.",
            adapter.name, adapter.driver, adapter.driver_info
        );
        readme.lines().any(|l| l == line)
    }

    /// Every stored frame, drawn again on lavapipe, is within the README's
    /// tolerance of the stored one; drawn on the very lavapipe version the
    /// README names, it is the stored frame byte for byte, as lavapipe of
    /// one version draws a frame the same way every run. Without lavapipe
    /// it says so and checks nothing.
    pub fn check_on_lavapipe(&self) {
        let Some((device, queue, info)) = lavapipe() else {
            eprintln!("skipped: no lavapipe adapter, which the reference frames are drawn on");
            return;
        };
        let same_version = self.drew_the_stored_frames(&info);
        println!(
            "lavapipe: {} ({}); the README's version: {same_version}",
            info.name, info.driver_info
        );
        for (genome, moment, size) in Self::shots() {
            let name = Self::file_name(genome, moment, size);
            let (stored_size, stored) = read_png(&self.dir().join(&name));
            assert_eq!(stored_size, size, "{name}");
            let drawn = self.draw(&device, &queue, genome, moment, size);
            let exact = drawn == stored;
            let outside = Self::outside_tolerance(&stored, &drawn);
            println!("{name}: identical {exact}; {outside:.3}% of pixels outside the tolerance");
            assert!(
                exact || !same_version,
                "{name}: drawn on the README's lavapipe, the frame differs from the stored one"
            );
            assert!(
                outside <= self.tolerance_percent,
                "{name}: {outside:.3}% of pixels have a channel more than {TOLERANCE_LEVELS} \
                 levels off"
            );
        }
    }

    /// Draws every frame on the default adapter (or the one `WGPU_BACKEND`
    /// picks) and prints how far each is from the stored one: the share of
    /// pixels with a channel more than N levels off, for several N. Last it
    /// prints the worst frame's share at each of the README table's levels
    /// as a row of that table.
    pub fn compare_with_this_adapter(&self) {
        let Some((device, queue)) = host_device() else {
            return;
        };
        let info = device.adapter_info();
        println!("adapter: {info:?}");
        let mut worst = [0.0_f64; TABLE_LEVELS.len()];
        for (genome, moment, size) in Self::shots() {
            let name = Self::file_name(genome, moment, size);
            let (_, stored) = read_png(&self.dir().join(&name));
            let drawn = self.draw(&device, &queue, genome, moment, size);
            let spread = spread(&stored, &drawn, &TABLE_LEVELS);
            for (w, (_, percent)) in worst.iter_mut().zip(&spread) {
                *w = w.max(*percent);
            }
            let row: Vec<String> = spread
                .into_iter()
                .map(|(n, percent)| format!(">{n}: {percent:.3}%"))
                .collect();
            println!("{name}: {}", row.join(", "));
        }
        let cells: String = worst
            .iter()
            .map(|&percent| {
                if percent == 0.0 {
                    " 0% |".to_owned()
                } else {
                    format!(" {percent:.3}% |")
                }
            })
            .collect();
        println!(
            "the README's row, worst frame at each level: | {}, {:?} |{cells}",
            info.name, info.backend
        );
    }

    /// Draws every frame on lavapipe and writes the frames and the README,
    /// when the set's update variable is 1.
    pub fn mint(&self) {
        if std::env::var(self.update_var).as_deref() != Ok("1") {
            eprintln!("skipped: set {}=1 to write the frames", self.update_var);
            return;
        }
        let (device, queue, info) = lavapipe().expect("lavapipe, which the frames are drawn on");
        let dir = self.dir();
        fs::create_dir_all(&dir).expect("the frames' folder");
        for (genome, moment, size) in Self::shots() {
            let name = Self::file_name(genome, moment, size);
            let pixels = self.draw(&device, &queue, genome, moment, size);
            write_png(&dir.join(&name), size, &pixels);
            println!("wrote {name}");
        }
        fs::write(dir.join("README.md"), self.readme(&info)).expect("the README");
        println!("wrote README.md");
    }
}
