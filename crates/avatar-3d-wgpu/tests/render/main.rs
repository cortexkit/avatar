//! Tests of the offscreen renderer. Everything but the `border` and `gpu`
//! modules runs without a GPU: the shader is validated with naga, and every
//! per-frame choice is checked on the CPU. The modules that use the
//! renderer's types build only with the default `gpu` feature; the rest
//! also build without it.

#[cfg(feature = "gpu")]
mod border;
mod faces;
mod genomes;
#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
mod knit;
mod layers;
#[cfg(feature = "gpu")]
mod pixel;
mod plaza;
mod shader;
#[cfg(feature = "gpu")]
mod targets;
mod upload;
mod view;
