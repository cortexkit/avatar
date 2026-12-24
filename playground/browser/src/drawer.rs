//! Draws prepared creatures onto an off-screen canvas with WebGPU.

use avatar::Mood;
use avatar_3d::model::camera::posed;
use avatar_3d::model::fit::{fit, rest_points, Bearing, Silhouette, Square};
use avatar_3d::model::{talk_binding, Model, TALK_FACES};
use avatar_3d::motion::{ActorState, Pose, Reaction, StatusLoop};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Item, Renderer, Scene};
use wasm_bindgen::prelude::*;

use crate::creature::{self, Kind, TEXTURE_PX};
use crate::{checked, mood, GENOME_LEN};

/// The renderer and the canvas it draws on.
#[wasm_bindgen]
pub struct Drawer {
    renderer: Renderer,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    canvas: web_sys::OffscreenCanvas,
}

/// A creature ready to be drawn, with everything it has been told so far.
#[wasm_bindgen]
pub struct Creature {
    kind: Kind,
    genome: Box<[u8; GENOME_LEN]>,
    model: Model,
    gpu: GpuRobot,
    actor: ActorState,
    /// The moods whose faces are on the GPU.
    faces: Vec<Mood>,
    /// The mood whose talking faces are.
    talking: Option<Mood>,
    /// The latest time given, which later times are never before.
    clock: f64,
    /// The rest pose as the camera's distance is worked out from it.
    rest: Silhouette,
    bearing: Bearing,
    /// The middle of the rest pose.
    origin: [f64; 3],
    /// The point on the floor under the middle of the body.
    ground: [f64; 3],
}

/// Turns WebGPU on for `canvas`. Fails when the browser has none.
#[wasm_bindgen]
pub async fn start(canvas: web_sys::OffscreenCanvas) -> Result<Drawer, String> {
    console_error_panic_hook::set_once();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::OffscreenCanvas(canvas.clone()))
        .map_err(|e| e.to_string())?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| e.to_string())?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await
        .map_err(|e| e.to_string())?;
    let format = surface
        .get_capabilities(&adapter)
        .formats
        .into_iter()
        .find(|f| !f.is_srgb() && avatar_3d_wgpu::HOST_TEXTURE_FORMATS.contains(f))
        .ok_or("the canvas offers no format the renderer draws into")?;
    let config = wgpu::SurfaceConfiguration {
        alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
        format,
        ..surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("the canvas has no configuration")?
    };
    Ok(Drawer {
        renderer: Renderer::from_device(device, queue),
        surface,
        config,
        canvas,
    })
}

#[wasm_bindgen]
impl Drawer {
    /// Builds the creature and uploads it. It is drawn first by
    /// [`Drawer::frame`].
    pub fn prepare(
        &self,
        avatar_type: &str,
        genome: &[u8],
        mood_name: &str,
    ) -> Result<Creature, String> {
        let kind = creature::kind(avatar_type)
            .ok_or_else(|| format!("{avatar_type:?} does not exist in 3D"))?;
        let genome = Box::new(*checked(genome)?);
        let mood = mood(mood_name)?;
        let mut model = creature::build(kind, &genome, mood)?;
        let gpu = self.renderer.upload_consuming(&mut model);
        let points = rest_points(&model);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let middle = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
        // As the apps fit a creature to its drawing: measured from the
        // plane through the middle of the body's outline.
        let origin = [middle[0], middle[1], 0.0];
        let bearing = Bearing::new(0.0, 0.0, origin);
        let mut actor = ActorState::new(&model, mood);
        actor.set_loop(0.0, status_loop(mood));
        Ok(Creature {
            kind,
            genome,
            gpu,
            actor,
            faces: vec![mood],
            talking: None,
            clock: 0.0,
            rest: Silhouette::new(&bearing, points),
            bearing,
            origin,
            ground: [middle[0], 0.0, middle[2]],
            model,
        })
    }

    /// Draws the creature as it is at `t` seconds onto the canvas, which
    /// becomes `width` by `height` pixels, over nothing.
    ///
    /// `square` is the edge its flat picture would have in pixels, which
    /// sets how large it is drawn; `(x, y)` is where the point between its
    /// feet lands. `yaw` turns the camera round it and `pitch` lifts it, in
    /// degrees.
    ///
    /// Returns the ground point as drawn, x and y, then the left, top, right
    /// and bottom of the creature without its dark line and shadow.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        creature: &mut Creature,
        t: f64,
        width: u32,
        height: u32,
        square: f64,
        x: f64,
        y: f64,
        yaw: f64,
        pitch: f64,
        shadow: bool,
    ) -> Result<Vec<f64>, String> {
        let limit = self.renderer.device().limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > limit || height > limit {
            return Err(format!(
                "no canvas of {width} by {height} pixels can be drawn"
            ));
        }
        let t = creature.at(t)?;
        let view = creature.view(width, height, square, [x, y], yaw, pitch)?;
        let face = creature.actor.face(&creature.model, t);
        self.stock(creature, &[face]);
        let pose = creature.actor.evaluate(&creature.model, t);
        if pose.speech > 0.0 {
            self.stock_talking(creature, face);
        }
        creature.actor.forget_before(&creature.model, t);

        if (self.config.width, self.config.height) != (width, height) {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(self.renderer.device(), &self.config);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            other => return Err(format!("the canvas gave no picture to draw on: {other:?}")),
        };
        let item = Item {
            robot: &creature.model,
            gpu: &creature.gpu,
            pose: &pose,
            offset: [0.0; 3],
            knit_detail_px: square,
        };
        let scene = Scene {
            view,
            width,
            height,
            background: Background::Transparent,
            shadows: shadow,
            items: &[item],
        };
        self.renderer.render_into(&scene, &frame.texture);
        self.renderer.queue().present(frame);
        Ok(creature.places(&pose, &view, width, height))
    }

    /// Changes how it feels, from `t` on: its face, its posture and what it
    /// does while it stays so.
    pub fn mood(&self, creature: &mut Creature, t: f64, name: &str) -> Result<(), String> {
        let mood = mood(name)?;
        let t = creature.at(t)?;
        creature.actor.wake(t);
        creature.actor.set_mood(t, mood);
        creature.actor.set_loop(t, status_loop(mood));
        self.stock_ahead(creature, t);
        Ok(())
    }

    /// Lets it react once: `hello`, `ask`, `done`, `blocked` or `poke`.
    pub fn react(&self, creature: &mut Creature, t: f64, name: &str) -> Result<(), String> {
        let reaction = match name {
            "hello" => Reaction::Hello,
            "ask" => Reaction::Ask,
            "done" => Reaction::Done,
            "blocked" => Reaction::Blocked,
            "poke" => Reaction::Poke,
            _ => return Err(format!("no reaction is called {name:?}")),
        };
        let t = creature.at(t)?;
        creature.actor.play(t, reaction);
        self.stock_ahead(creature, t);
        Ok(())
    }

    /// Gives it the level of its voice at `t`, from 0 for silence to 1; a
    /// page gives one about every tenth of a second while it speaks, and 0
    /// at the end.
    pub fn speak(&self, creature: &mut Creature, t: f64, level: f64) -> Result<(), String> {
        let t = creature.at(t)?;
        let level = if level.is_finite() { level } else { 0.0 };
        creature.actor.speak(t, level.clamp(0.0, 1.0));
        Ok(())
    }
}

impl Drawer {
    /// Brings the faces of `moods` onto the GPU that are not there yet.
    fn stock(&self, creature: &mut Creature, moods: &[Mood]) {
        for &mood in moods {
            if creature.faces.contains(&mood) {
                continue;
            }
            let fresh = creature::face_set(creature.kind, &creature.genome, mood);
            let keep = creature.gpu.residency().resident();
            self.renderer
                .restock(&mut creature.gpu, TEXTURE_PX, &keep, fresh);
            creature.faces.push(mood);
        }
    }

    /// Brings every face onto the GPU that what it was told so far will
    /// show, so that no frame waits for one.
    fn stock_ahead(&self, creature: &mut Creature, t: f64) {
        let moods: Vec<Mood> = creature
            .actor
            .face_moments(&creature.model, t)
            .into_iter()
            .map(|(_, mood)| mood)
            .collect();
        self.stock(creature, &moods);
    }

    /// Brings the speaking mouths of `mood` onto the GPU, in place of
    /// another mood's.
    fn stock_talking(&self, creature: &mut Creature, mood: Mood) {
        if creature.talking == Some(mood) || talk_binding(&creature.model).is_none() {
            return;
        }
        let first = creature.model.textures.len();
        let fresh = creature::talking_faces(creature.kind, &creature.genome, mood)
            .into_iter()
            .map(|(index, pixels)| (first + index, pixels))
            .collect();
        let mut keep = creature.gpu.residency().resident();
        keep.retain(|slot| !(first..first + TALK_FACES).contains(slot));
        self.renderer
            .restock(&mut creature.gpu, TEXTURE_PX, &keep, fresh);
        creature.talking = Some(mood);
    }
}

impl Creature {
    /// `t` as the creature's clock takes it: never before a time it was
    /// given already.
    fn at(&mut self, t: f64) -> Result<f64, String> {
        if !t.is_finite() {
            return Err(format!("{t} is not a time in seconds"));
        }
        self.clock = self.clock.max(t);
        Ok(self.clock)
    }

    /// The camera that shows the creature as large as its picture in a
    /// square of this edge, turned to `yaw` and `pitch`, with its ground
    /// point at `at`.
    fn view(
        &self,
        width: u32,
        height: u32,
        square: f64,
        at: [f64; 2],
        yaw: f64,
        pitch: f64,
    ) -> Result<View, String> {
        if ![square, at[0], at[1], yaw, pitch]
            .iter()
            .all(|v| v.is_finite())
            || square < 8.0
            || pitch.abs() > 80.0
        {
            return Err(
                "a square of 8 pixels or more, a place, and a pitch of at most 80 \
                        degrees are needed"
                    .into(),
            );
        }
        let picture = self.model.picture().ok_or("the creature has no picture")?;
        let ink = picture.ink_in_square(Some(square.round() as u32));
        let (w, h) = (f64::from(width), f64::from(height));
        let place = Square {
            x: 0.0,
            y: 0.0,
            edge: square,
        };
        let fitted = fit(&self.rest, &self.bearing, ink, w, h, place)
            .ok_or("the creature does not fit such a canvas")?;
        let level = View {
            target: self.origin,
            shift: [0.0, 0.0],
            ..View::from(&fitted.camera())
        };
        let turned = level.orbit(yaw, pitch);
        let [x, y] = turned
            .to_screen(self.ground, width, height)
            .ok_or("the ground lies behind the camera")?;
        // The lens shift moves the whole picture, so the creature is seen
        // from the same side wherever it stands on the canvas.
        Ok(View {
            shift: [2.0 * (at[0] - x) / w, -2.0 * (at[1] - y) / h],
            ..turned
        })
    }

    /// Where the ground point and the creature's edges are in a frame.
    fn places(&self, pose: &Pose, view: &View, width: u32, height: u32) -> Vec<f64> {
        let projector = view.projector();
        let (w, h) = (f64::from(width), f64::from(height));
        let on_canvas = |p: [f64; 3]| {
            projector
                .project(p)
                .map(|[x, y, _]| [0.5 * (1.0 + x) * w, 0.5 * (1.0 - y) * h])
        };
        let ground = on_canvas(self.ground).unwrap_or([f64::NAN; 2]);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for part in &self.model.parts {
            for i in 0..part.mesh.positions.len() {
                if let Some(p) = on_canvas(posed(&self.model, part, i, pose)) {
                    for k in 0..2 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
        }
        vec![ground[0], ground[1], lo[0], lo[1], hi[0], hi[1]]
    }
}

/// What a creature keeps doing in a mood, as the phone lets it.
fn status_loop(mood: Mood) -> Option<StatusLoop> {
    match mood {
        Mood::Working => Some(StatusLoop::Working),
        Mood::Waiting => Some(StatusLoop::Waiting),
        Mood::Blocked => Some(StatusLoop::Blocked),
        Mood::Sleepy => Some(StatusLoop::Sleepy),
        _ => None,
    }
}
