//! Tests of the 3D small robots, through the public data only.

#[path = "../../examples/robot_pins/cases.rs"]
mod cases;
#[path = "../../examples/shared/drawn.rs"]
mod drawn;
#[path = "../../examples/robot_pins/rests.rs"]
mod rests;
#[path = "../../examples/robot_pins/scripts.rs"]
mod scripts;
#[path = "../../examples/robot_pins/speech.rs"]
mod speech;

mod actor_state;
mod bound;
mod builder;
mod cameras;
mod containment;
mod faces;
mod ground;
mod grown;
mod grown_motion;
mod grown_silhouette;
mod mapping;
mod motion;
mod motion_faces;
mod motion_floor;
mod motion_values;
mod rest;
mod roots;
mod same_individual;
mod separation;
mod skinning;
mod speaking;
mod talking;
mod textures;
mod versions;
